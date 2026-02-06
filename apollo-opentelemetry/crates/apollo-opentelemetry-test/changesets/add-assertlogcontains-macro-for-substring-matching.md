---
type: feat
description: add assert_log_contains macro for substring matching
---

The new `assert_log_contains!` macro allows matching log messages by substring
rather than requiring exact matches. This is useful when log messages contain
dynamic content like timestamps or IDs but you want to verify a specific part
of the message.