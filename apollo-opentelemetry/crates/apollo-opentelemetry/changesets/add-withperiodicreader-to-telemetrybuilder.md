---
type: feat
description: add `with_periodic_reader` to TelemetryBuilder
---

Enables push-based metric export by allowing users to add a `PeriodicReader` to the telemetry configuration programmatically.

For example:
                                                                                                                                                                                                                       
```
let telemetry = Telemetry::builder(config)                                                                                                                                                                                                                                                              
    .with_periodic_reader(reader)                                                                                                                                                                                                                                                                       
    .build()                                                                                                                                                                                                                                                                                            
    .unwrap();
```        