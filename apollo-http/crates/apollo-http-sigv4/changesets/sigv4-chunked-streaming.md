---
type: feat
description: add chunked SigV4 signing for large S3 uploads
---

`SigV4SigningLayer` can now stream large request bodies to S3 using
`STREAMING-AWS4-HMAC-SHA256-PAYLOAD` rather than buffering the entire body
in memory. Enable it with `body_signing: chunked` in `SigV4Config`:

```yaml
region: us-east-1
service_name: s3
credentials:
  default_chain: {}
body_signing:
  chunked:
    threshold: "4 MiB"   # bodies larger than this stream as signed chunks
    chunk_size: "256 KiB" # size of each chunk
```

Bodies at or below `threshold` (default `"1 MiB"`) continue to use buffered
signing. Only Amazon S3 and MinIO accept the `aws-chunked` wire format;
other S3-compatible providers (Cloudflare R2, DigitalOcean Spaces, Backblaze
B2) do not support it.
