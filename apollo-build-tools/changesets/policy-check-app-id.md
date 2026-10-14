---
type: feat
description: let `repository.toml` give an app actor's numeric ID
---

An app in `[actors.*]` can now give its app ID, as in
`bypass = { app = "apollo-marvin", id = 2990044 }`. `policy check` then uses that ID and
doesn't look the app up, so a private app no longer needs a token that can see it.
