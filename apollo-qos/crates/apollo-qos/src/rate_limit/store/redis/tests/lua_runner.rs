//! A test runner that executes the crate's Lua script in-process under Lua 5.1, the version
//! Redis embeds, against an in-memory store with a controllable clock.
//!
//! It lets the script run the shared GCRA vectors at exact times, which a real Redis clock does
//! not allow, and records every call for grouping assertions.

use crate::rate_limit::store::redis::GCRA_SCRIPT;
use crate::rate_limit::store::redis::RedisScriptRunner;
use crate::rate_limit::store::redis::ScriptReply;
use bytes::Bytes;
use mlua::Lua;
use mlua::Value;
use std::collections::HashMap;
use std::collections::HashSet;
use std::future::Future;
use std::sync::Arc;
use std::sync::Mutex;
use tower::BoxError;

/// A stored value: a string, or a value of another Redis type that string commands reject.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Stored {
    Text(String),
    Hash,
}

#[derive(Default)]
struct Store {
    /// Value and optional expiry in epoch milliseconds, by key.
    values: HashMap<String, (Stored, Option<u64>)>,
    now_us: u64,
}

impl Store {
    fn get(&self, key: &str) -> Option<&Stored> {
        let (value, expiry_ms) = self.values.get(key)?;
        let expired = expiry_ms.is_some_and(|expiry_ms| self.now_us / 1000 >= expiry_ms);
        (!expired).then_some(value)
    }

    /// Run one command, returning a Redis error reply as `Err`.
    fn command(&mut self, lua: &Lua, args: &[String]) -> Result<Value, String> {
        let lua_error = |error: mlua::Error| error.to_string();
        match args {
            [command, key] if command == "GET" => match self.get(key) {
                Some(Stored::Text(value)) => {
                    Ok(Value::String(lua.create_string(value).map_err(lua_error)?))
                }
                Some(Stored::Hash) => {
                    Err("WRONGTYPE Operation against a key holding the wrong kind of value".into())
                }
                None => Ok(Value::Boolean(false)),
            },
            [command, key, value, option, expiry_ms] if command == "SET" && option == "PXAT" => {
                let expiry_ms = expiry_ms.parse().map_err(|_| "ERR invalid expire time")?;
                self.values
                    .insert(key.clone(), (Stored::Text(value.clone()), Some(expiry_ms)));
                Ok(Value::Boolean(true))
            }
            [command] if command == "TIME" => {
                let time = lua.create_table().map_err(lua_error)?;
                time.push((self.now_us / 1_000_000).to_string())
                    .map_err(lua_error)?;
                time.push((self.now_us % 1_000_000).to_string())
                    .map_err(lua_error)?;
                Ok(Value::Table(time))
            }
            _ => Err(format!("ERR unsupported call {args:?}")),
        }
    }
}

pub(crate) struct LuaRunner {
    cluster: bool,
    store: Arc<Mutex<Store>>,
    /// Keys whose script calls fail as if the connection dropped.
    failing_keys: HashSet<String>,
    /// The keys of every script call, in call order.
    calls: Mutex<Vec<Vec<String>>>,
}

impl LuaRunner {
    pub(crate) fn new(cluster: bool) -> Self {
        Self {
            cluster,
            store: Arc::default(),
            failing_keys: HashSet::new(),
            calls: Mutex::default(),
        }
    }

    pub(crate) fn failing_key(mut self, key: String) -> Self {
        self.failing_keys.insert(key);
        self
    }

    pub(crate) fn store_handle(&self) -> LuaStore {
        LuaStore(self.store.clone())
    }

    pub(crate) fn calls(&self) -> Vec<Vec<String>> {
        self.calls.lock().unwrap().clone()
    }

    fn execute(&self, keys: &[String], args: &[Bytes]) -> mlua::Result<ScriptReply> {
        let lua = Lua::new();
        let redis = lua.create_table()?;
        // `redis.call` raises an error reply, aborting the script; `redis.pcall` returns it as a
        // table with an `err` field.
        let store = self.store.clone();
        redis.set(
            "call",
            lua.create_function(move |lua, args: mlua::Variadic<String>| {
                store
                    .lock()
                    .unwrap()
                    .command(lua, &args)
                    .map_err(mlua::Error::external)
            })?,
        )?;
        let store = self.store.clone();
        redis.set(
            "pcall",
            lua.create_function(move |lua, args: mlua::Variadic<String>| {
                match store.lock().unwrap().command(lua, &args) {
                    Ok(value) => Ok(value),
                    Err(message) => {
                        let reply = lua.create_table()?;
                        reply.set("err", message)?;
                        Ok(Value::Table(reply))
                    }
                }
            })?,
        )?;
        redis.set(
            "error_reply",
            lua.create_function(|lua, message: String| {
                let reply = lua.create_table()?;
                reply.set("err", message)?;
                Ok(reply)
            })?,
        )?;
        lua.globals().set("redis", redis)?;
        lua.globals().set("KEYS", keys.to_vec())?;
        let args = args
            .iter()
            .map(|arg| lua.create_string(arg))
            .collect::<mlua::Result<Vec<_>>>()?;
        lua.globals().set("ARGV", args)?;
        convert(lua.load(GCRA_SCRIPT).eval()?)
    }
}

/// Access to a [`LuaRunner`]'s store after the runner moves into a service.
#[derive(Clone)]
pub(crate) struct LuaStore(Arc<Mutex<Store>>);

impl LuaStore {
    pub(crate) fn set_now_us(&self, now_us: u64) {
        self.0.lock().unwrap().now_us = now_us;
    }

    pub(crate) fn set(&self, key: &str, value: Stored) {
        self.0
            .lock()
            .unwrap()
            .values
            .insert(key.to_string(), (value, None));
    }

    pub(crate) fn get(&self, key: &str) -> Option<Stored> {
        self.0.lock().unwrap().get(key).cloned()
    }

    pub(crate) fn expiry_ms(&self, key: &str) -> Option<u64> {
        self.0.lock().unwrap().values.get(key)?.1
    }
}

fn convert(value: Value) -> mlua::Result<ScriptReply> {
    Ok(match value {
        Value::String(text) => ScriptReply::Bulk(Bytes::copy_from_slice(&text.as_bytes())),
        Value::Table(table) => {
            if let Some(message) = table.get::<Option<String>>("err")? {
                return Err(mlua::Error::external(message));
            }
            ScriptReply::Array(
                table
                    .sequence_values::<Value>()
                    .map(|value| convert(value?))
                    .collect::<mlua::Result<_>>()?,
            )
        }
        _ => ScriptReply::Other,
    })
}

impl RedisScriptRunner for LuaRunner {
    fn is_cluster(&self) -> bool {
        self.cluster
    }

    fn run(
        &self,
        keys: Vec<String>,
        args: Vec<Bytes>,
    ) -> impl Future<Output = Result<ScriptReply, BoxError>> + Send {
        let fails = keys.iter().any(|key| self.failing_keys.contains(key));
        self.calls.lock().unwrap().push(keys.clone());
        let result = if fails {
            Err(BoxError::from("connection dropped"))
        } else {
            self.execute(&keys, &args).map_err(BoxError::from)
        };
        async move { result }
    }
}
