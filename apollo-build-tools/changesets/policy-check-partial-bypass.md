---
type: fix
description: report bypass drift that doesn't depend on an actor `policy check` couldn't look up
---

When `policy check` couldn't look up an actor a ruleset's bypass list names, it listed the
whole list as unverified, so extra entries such as deploy keys or a role went unreported.
Now only the live entries of that actor's kind (app, team or user) that no other declared
actor matches are unverified, along with the actor. Every other entry is compared, and the
actor is reported as missing when no entry of its kind is left.
