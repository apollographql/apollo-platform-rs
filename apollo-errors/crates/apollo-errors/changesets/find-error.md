---
type: feat
description: borrow one error by type out of the chain it arrived in with `find_in`
---

`find_in` borrows an error of a given type out of an error or anything it holds as a source, so a
caller can act on one specific failure — rendering its own response for it, retrying it, counting
it — and pass everything else along untouched. Dereference a boxed error to pass it in:
`find_in::<RateLimited>(&*boxed)`.
