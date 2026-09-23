//! A test runner that executes the crate's Lua script in-process under Lua 5.1, the version
//! Redis embeds, against an in-memory store with a controllable clock.
//!
//! It lets the script run the shared GCRA vectors at exact times, which a real Redis clock does
//! not allow, and records every call for grouping assertions.

use crate::rate_limit::store::Namespace;
use crate::rate_limit::store::StoreKey;
use crate::rate_limit::store::redis::RedisScriptRunner;
use crate::rate_limit::store::redis::Script;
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

#[derive(Default)]
struct Store {
    /// Value and optional expiry in epoch milliseconds, by key.
    values: HashMap<String, (String, Option<u64>)>,
    now_us: u64,
}

impl Store {
    fn get(&self, key: &str) -> Option<&str> {
        let (value, expiry_ms) = self.values.get(key)?;
        let expired = expiry_ms.is_some_and(|expiry_ms| self.now_us / 1000 >= expiry_ms);
        (!expired).then_some(value.as_str())
    }
}

pub(crate) struct LuaRunner {
    namespace: Namespace,
    cluster: bool,
    store: Arc<Mutex<Store>>,
    /// Slots whose script calls fail as if the connection dropped.
    failing_slots: HashSet<u16>,
    /// The keys of every script call, in call order.
    calls: Mutex<Vec<Vec<String>>>,
}

impl LuaRunner {
    pub(crate) fn new(cluster: bool) -> Self {
        Self {
            namespace: Namespace::new("test").unwrap(),
            cluster,
            store: Arc::default(),
            failing_slots: HashSet::new(),
            calls: Mutex::default(),
        }
    }

    pub(crate) fn failing_slot(mut self, slot: u16) -> Self {
        self.failing_slots.insert(slot);
        self
    }

    pub(crate) fn store_handle(&self) -> LuaStore {
        LuaStore(self.store.clone())
    }

    pub(crate) fn calls(&self) -> Vec<Vec<String>> {
        self.calls.lock().unwrap().clone()
    }

    pub(crate) fn redis_key(&self, key: &StoreKey) -> String {
        key.to_redis_key(&self.namespace)
    }

    fn execute(
        &self,
        script: &Script,
        keys: &[String],
        args: &[Bytes],
    ) -> mlua::Result<ScriptReply> {
        let lua = Lua::new();
        let redis = lua.create_table()?;
        let store = self.store.clone();
        redis.set(
            "call",
            lua.create_function(move |lua, args: mlua::Variadic<String>| {
                let mut store = store.lock().unwrap();
                match args.as_slice() {
                    [command, key] if command == "GET" => Ok(match store.get(key) {
                        Some(value) => Value::String(lua.create_string(value)?),
                        None => Value::Boolean(false),
                    }),
                    [command, key, value] if command == "SET" => {
                        store.values.insert(key.clone(), (value.clone(), None));
                        Ok(Value::Boolean(true))
                    }
                    [command, key, expiry_ms] if command == "PEXPIREAT" => {
                        let expiry_ms = expiry_ms.parse().map_err(mlua::Error::external)?;
                        if let Some(entry) = store.values.get_mut(key) {
                            entry.1 = Some(expiry_ms);
                        }
                        Ok(Value::Integer(1))
                    }
                    [command] if command == "TIME" => {
                        let time = lua.create_table()?;
                        time.push((store.now_us / 1_000_000).to_string())?;
                        time.push((store.now_us % 1_000_000).to_string())?;
                        Ok(Value::Table(time))
                    }
                    _ => Err(mlua::Error::external(format!("unsupported call {args:?}"))),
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
        convert(lua.load(script.source()).eval()?)
    }
}

/// Access to a [`LuaRunner`]'s store after the runner moves into a service.
#[derive(Clone)]
pub(crate) struct LuaStore(Arc<Mutex<Store>>);

impl LuaStore {
    pub(crate) fn set_now_us(&self, now_us: u64) {
        self.0.lock().unwrap().now_us = now_us;
    }

    pub(crate) fn set(&self, key: &str, value: &str) {
        self.0
            .lock()
            .unwrap()
            .values
            .insert(key.to_string(), (value.to_string(), None));
    }

    pub(crate) fn get(&self, key: &str) -> Option<String> {
        self.0.lock().unwrap().get(key).map(str::to_string)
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
        script: &'static Script,
        keys: Vec<StoreKey>,
        args: Vec<Bytes>,
    ) -> impl Future<Output = Result<ScriptReply, BoxError>> + Send {
        let fails = keys
            .iter()
            .any(|key| self.failing_slots.contains(&key.slot()));
        let keys: Vec<String> = keys.iter().map(|key| self.redis_key(key)).collect();
        self.calls.lock().unwrap().push(keys.clone());
        let result = if fails {
            Err(BoxError::from("connection dropped"))
        } else {
            self.execute(script, &keys, &args).map_err(BoxError::from)
        };
        async move { result }
    }
}
