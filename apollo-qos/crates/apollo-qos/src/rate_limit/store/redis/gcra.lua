-- Atomic GCRA checks for shared rate-limit budgets, version 1.
--
-- KEYS: 1 to 64 distinct budget keys.
-- ARGV: "1", then max and per (microseconds) for each key, as canonical decimal strings.
--
-- Stored state is "1:W:R": the theoretical arrival time W + R/max microseconds.
-- The reply has one entry per key, in KEYS order:
--   {"ok", admitted, remaining, reset_after_us, retry_after_us}  ("0"/"1" admitted; retry "0" on admission)
--   {"error", "protocol"}  malformed state, a key holding a non-string value, or state or clock
--                          outside the exact range; state untouched
--
-- Every number stays an integer below 2^53, so Lua's doubles represent it exactly.
-- Needs Redis 6.2 or later, for SET ... PXAT.

local LIMIT = 4503599627370495 -- 2^52 - 1
local MAX_BURST = 1000000
local MAX_PER_US = 86400000000

-- A canonical unsigned decimal no greater than LIMIT, or nil.
local function canonical(text)
  if type(text) ~= "string" or #text == 0 or #text > 16 or not string.match(text, "^%d+$") then
    return nil
  end
  if #text > 1 and string.sub(text, 1, 1) == "0" then
    return nil
  end
  local number = tonumber(text)
  if number > LIMIT then
    return nil
  end
  return number
end

local function decimal(number)
  return string.format("%.0f", number)
end

-- Floor quotient and remainder of non-negative integers, corrected for floating-point division.
local function divmod(dividend, divisor)
  local quotient = math.floor(dividend / divisor)
  local remainder = dividend - quotient * divisor
  if remainder < 0 then
    quotient = quotient - 1
    remainder = remainder + divisor
  elseif remainder >= divisor then
    quotient = quotient + 1
    remainder = remainder - divisor
  end
  return quotient, remainder
end

local function ceil_div(dividend, divisor)
  local quotient, remainder = divmod(dividend, divisor)
  if remainder > 0 then
    return quotient + 1
  end
  return quotient
end

local PROTOCOL_ERROR = { "error", "protocol" }

local function check(key, max, per, now)
  if now > LIMIT - per then
    return PROTOCOL_ERROR
  end
  local allowance = max * per

  local debt = 0
  -- pcall, because GET raises WRONGTYPE for a key holding another type, and an error raised here
  -- would abort the script after earlier keys in the batch had already been written.
  local stored = redis.pcall("GET", key)
  if type(stored) == "table" then
    return PROTOCOL_ERROR
  end
  if stored then
    local whole_text, remainder_text = string.match(stored, "^1:(%d+):(%d+)$")
    local whole = canonical(whole_text)
    local remainder = canonical(remainder_text)
    if not whole or not remainder or remainder >= max then
      return PROTOCOL_ERROR
    end
    if whole >= now then
      -- Bound before multiplying: more than `per` ahead holds more than a full allowance.
      if whole - now > per then
        return PROTOCOL_ERROR
      end
      debt = (whole - now) * max + remainder
    end
    if debt > allowance then
      return PROTOCOL_ERROR
    end
  end

  local admitted_debt = debt + per
  if admitted_debt <= allowance then
    local ahead, remainder = divmod(admitted_debt, max)
    local whole = now + ahead
    -- Expire at the theoretical arrival time, rounded up to whole milliseconds.
    local expiry_ms, sub_ms = divmod(whole, 1000)
    if sub_ms > 0 or remainder > 0 then
      expiry_ms = expiry_ms + 1
    end
    redis.call("SET", key, "1:" .. decimal(whole) .. ":" .. decimal(remainder),
      "PXAT", decimal(expiry_ms))
    return {
      "ok",
      "1",
      decimal((divmod(allowance - admitted_debt, per))),
      decimal(ceil_div(admitted_debt, max)),
      "0",
    }
  end

  return {
    "ok",
    "0",
    decimal((divmod(allowance - debt, per))),
    decimal(ceil_div(debt, max)),
    decimal(ceil_div(admitted_debt - allowance, max)),
  }
end

-- Validate the whole call before writing anything.
if ARGV[1] ~= "1" then
  return redis.error_reply("ERR rl1: unsupported argument version")
end
local count = #KEYS
if count < 1 or count > 64 or #ARGV ~= 1 + 2 * count then
  return redis.error_reply("ERR rl1: invalid argument count")
end
local rates = {}
local seen = {}
for index = 1, count do
  if seen[KEYS[index]] then
    return redis.error_reply("ERR rl1: duplicate key")
  end
  seen[KEYS[index]] = true
  local max = canonical(ARGV[2 * index])
  local per = canonical(ARGV[2 * index + 1])
  if not max or not per or max < 1 or max > MAX_BURST or per < 1 or per > MAX_PER_US
      or max * per > LIMIT then
    return redis.error_reply("ERR rl1: invalid rate")
  end
  rates[index] = { max, per }
end

-- One clock sample for the whole batch.
local time = redis.call("TIME")
local seconds = canonical(time[1])
local micros = canonical(time[2])
if not seconds or not micros or micros >= 1000000 then
  return redis.error_reply("ERR rl1: invalid server time")
end
local now = seconds * 1000000 + micros

local replies = {}
for index = 1, count do
  replies[index] = check(KEYS[index], rates[index][1], rates[index][2], now)
end
return replies
