# Research: Safe and Fast Asset Handling

## R1. Serving files safely

**Finding**: `GET /files/{id}` needs no sign-in and sends only a content type guessed from the name. Artifact content is `inline`. The WebUI keeps its token in `localStorage` on the same origin.

**Decision**: one policy for every stored file:
- always `X-Content-Type-Options: nosniff` and `Referrer-Policy: no-referrer`;
- `Content-Security-Policy: sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:; media-src 'self'`, except for PDF, which leaves out `sandbox`;
- `inline` only for raster images, audio, video, PDF and `text/plain`; everything else, HTML and SVG included, is `attachment`.

**Rationale**: `<img>`, `<audio>`, `<video>` and `fetch` ignore both the disposition and the document policy, so in-app previews are unaffected. An allowlist fails safe for unknown types.

**Alternatives**: a separate origin for files (needs a second host, against the zero-setup rule); only `attachment` (one missed type is an exploit).

## R2. Files on a cluster

**Finding**: `VizierDependencies::new` subscribes every node to `files.cmd`. A subscription receives every message and `request` returns the first reply. So all nodes answer: an upload can be stored several times or fail with "the staged file is gone", and each read leaves staged copies behind. Found by reading; to be reproduced on the harness first.

**Decision**: remove `files.cmd`. Every node already has the shared blob store and database, so callers use `FileManager` directly. At startup `staging/` is deleted, logged and retried on failure, never blocking (#82).

**Rationale**: no protocol is simpler than a fixed one. Cluster nodes must run the exact same version, so no node still sends the command.

**Alternatives**: queue groups (a new `Messaging` primitive for every backend); subscribing workers only (still duplicates with two workers).

## R3. One stored copy

**Finding**: a WebUI attachment is stored on upload, copied by `topic.rs` (and `service/agents.rs`) when the message arrives, and copied again by `store_session_file`.

**Decision**: `FileManager::adopt(attachment)` returns an existing upload as it is and stores anything else. The session file records the same `file_id`. Clearing or deleting session files removes the bytes only when `is_upload_referenced` says nothing uses them.

**Rationale**: today the message shows its own copy, so clearing files leaves it visible. The stricter check keeps that with one copy.

**Alternatives**: deduplicating by content hash (needs hashing and an index, and solves more than is asked).

## R4. Where previews are made

**Decision**: in `vizier-core`, called by the gateway on first request, cached in the blob store under `previews/`. No role.

**Rationale**: covers old files, needs no queue, and any node reuses the result. Two nodes making the same preview write the same bytes to one key, atomically.

**Alternatives**: at upload time (delays uploads, misses old files); a media role (deployment and failure modes without a measured need).

## R5. Image library and formats

**Decision**: `image` 0.25 with `jpeg`, `png`, `gif`, `webp`. The type is read from the bytes, not the name. Output is JPEG, or PNG when there is transparency. Orientation from the file is applied. An animation gives its first frame.

**Rationale**: already compiled through `pdf-agent`, and the app uses it directly. Its WebP encoder is lossless only, so JPEG is smaller for photos.

**Alternatives**: libvips or ImageMagick (system libraries); `fast_image_resize` (another crate, no measured need).

## R6. Sizes

**Decision**: `card` is 480 px and `screen` 2560 px on the long edge. An original already within the size, and small enough, is served as it is. `screen` of an animated image is the original.

**Rationale**: 480 covers a gallery column on a high-density screen. 2560 is close to the 2576 px that Claude's high-resolution tier uses, and under the 3000 px limit for requests with more than 20 images, so one copy serves people and models.

## R7. Model images

**Finding**: images go to providers as stored. Claude allows 8000 px and 10 MB base64 per image, 5 MB on Bedrock ([vision limits](https://platform.claude.com/docs/en/build-with-claude/vision)). OpenAI's limits vary by model.

**Decision**: an image over 2560 px or 3.75 MB raw (5 MB as base64) is replaced by its `screen` copy, re-encoded at lower quality if still too large. Smaller ones pass unaltered. If it can't be reduced, the original is sent as today. Uploads and artifacts use the cached copy; loose bytes are reduced in memory.

**Rationale**: one conservative bound needs no per-provider table. Tools read through `FileManager` and keep the original.

## R8. Bounding the work

**Decision**: a node-wide budget of 512 MB, taken in proportion to the decoded size read from the header before decoding. Images over 128 megapixels are refused. Work runs in `spawn_blocking`; requests for the same missing preview share one job.

**Rationale**: a header can claim any size. 128 megapixels covers today's largest phone photos.

## R9. Browser caching

**Decision**:
- uploads and their previews: `private, max-age=31536000, immutable`;
- artifact content with `?v=<current version>`: the same, plus `Vary: Authorization`;
- artifact content without `v`, or with an old one: `private, no-cache` with an `ETag`, answering `304`.

**Rationale**: an upload never changes under its id, and artifact versions are separate objects. `Vary` stops two people sharing a browser from reading each other's cached artifact.

**Open measurement**: whether CEF caches the `vizier-asset` scheme (see Risks in the plan).

## R10. Upload transport

**Finding**: `BlobStore::put_stream` exists for both backends. The WebUI's `transport.upload` already sends forms with progress; agent import uses it.

**Decision**: `POST /files/upload` also accepts `multipart/form-data` and streams it into the store. The base64 JSON body stays for existing clients (#82). gRPC stays unary, bounded by its message size and the same limit.

**Rationale**: one operation, no new endpoint. The spec's memory requirement applies to the new body; the old one can't meet it.

**Alternatives**: presigned S3 uploads (S3 only, bypasses the limit); resumable uploads (out of scope).

## R11. The limit

**Decision**: `uploads.max_mb` in the config file, `--max-upload-mb`, and `VIZIER_MAX_UPLOAD_MB` for Docker. Default 25; `0` means none. The desktop's engine starts with `0`, or `max_upload_mb` from `desktop.json`. `GET /utils/capabilities` reports `max_upload_bytes`, null for none. Channels check the size a platform reports before downloading. An agent's own output is not an upload and is not limited.

**Rationale**: follows how other server settings work. It applies at the next start, like them. The desktop has no control for it in its settings screen yet; that would need a mockup.

## R12. Desktop uploads

**Finding**: `invoke` hands the shell the whole body in one call, so there is no progress and the file is in memory more than once.

**Decision**: the page sends 4 MB parts through three commands; the shell feeds them into a streaming request. Each part is acknowledged once the engine took it, which gives both progress and back pressure. See [contracts/desktop-upload.md](contracts/desktop-upload.md).

**Alternatives**: passing file paths (dropped and pasted files have none); a scheme POST (body still arrives whole).
