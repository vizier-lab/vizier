# Quickstart: verifying asset handling

Run `just run` with an agent on the `dummyplug` provider. `$T` is a sign-in token, `$B` is `http://localhost:9999/api/v1`.

## 1. Files can't run as Vizier

```sh
printf '<script>document.title=localStorage.getItem("auth_token")</script>' > /tmp/x.html
curl -s -H "Authorization: Bearer $T" -F file=@/tmp/x.html $B/files/upload
curl -sI -X GET $B/files/<file_id>
```

Expect `nosniff`, the `sandbox` policy and `attachment`. Repeat with an SVG and with an artifact. While signed in, open each address in the browser: it downloads or shows nothing, and never reads the token. Images, PDF, sound, video, CSV and markdown still preview in the app.

## 2. One copy

1. In chat, attach a photo and send the message `tools`.
2. Expect one new folder under `<workspace>/uploads/` and no `staging/`.
3. Clear the conversation's files. The photo on the message still shows.

Cluster: `cargo test -p vizier-fleet --test files` stores 100 uploads from three nodes and expects 100 objects and nothing staged.

## 3. Previews and caching

1. Add 30 photos of about 5 MB as artifacts and open the gallery with the network panel open. Transfer is under 15 MB and every card shows its picture, including one over 8 MB.
2. Leave and return, then reload: no image content is transferred.
3. Replace one artifact: the new picture shows.
4. Delete it: its folder under `<workspace>/previews/` is gone.
5. Upload a PNG whose header claims 60000 × 60000: the card shows its name, memory stays flat.
6. Repeat 1 and 2 in the desktop app, on the local engine and on a server account.

## 4. Models

The test provider doesn't show the image bytes it was given, so their size is checked by `cargo test -p vizier-core model_image`, which reads the prepared request.

A chat attachment becomes a session file; the image goes to the model when the agent opens it with `read_image_file`.

1. Give the agent the image reading tool, attach a photo over 2560 px with `hello`, then send `{"tool":"execute_python","arguments":{"intent":"check","code":"read_image_file(filename='photo.jpg')"}}`. One file appears at `<workspace>/previews/uploads/<file_id>/screen`.
2. Send it again: that file's modification time does not change.
3. Send the same with `list_session_files()`: the size shown is the original's.
4. Live provider, marked as such: send a 20 MB photo to a Claude model and ask what it shows.

## 5. Uploads

1. `curl` a 26 MB file: `413`, `file_too_large`, the limit named, nothing stored. `GET $B/utils/capabilities` shows `max_upload_bytes`.
2. Restart with `--max-upload-mb 0`: the same file uploads and the field is null.
3. Send ten 25 MB files at once and watch the server's memory: it grows by less than 50 MB.
4. Upload with the base64 JSON body: still works.
5. In the composer, with the network throttled, follow the mockup: progress per file, "Saving…", cancel one, cancel all, stop the server mid-upload, send again. Only the failed file is sent again and the message goes once.
6. Desktop app, local engine: attach a 500 MB file. Progress moves, the app stays responsive, and memory stays far below the file's size.

## Results, 26 December 2026

On a debug build on macOS, SQLite and local files, with the offline test model. The browser was headless Chromium.

| Check | Result |
|---|---|
| 1. HTML and SVG | `nosniff`, the sandbox policy and `attachment` on both |
| 2. One copy | one object per attached file under `uploads/`, no `staging/` |
| 3. Gallery of 30 photos of 4.7 MB, one of 9.2 MB | it loads 12 at a time: 1.68 MB for each 12, so about 4 MB for 30 |
| 3. Leave and return, then reload | no image content transferred for cards already seen |
| 4. Photo for the model | a 2.9 MB, 4000 px photo went as 1.45 MB; the second read reused the copy; `list_session_files` gave the original size |
| 5. Over the limit | `413 file_too_large` naming 25 MB, nothing stored |
| 5. Ten files of 24.4 MB at once | server memory went from 54 MB to a 74 MB peak |
| 5. Base64 body | stored |
| 5. Connection cut mid-upload | the message stayed in the box, only the failed file was sent again, and the message went once |
| 1. Opened in a tab | JPEG, WAV, WebM, PDF and text show; HTML, SVG, CSV and markdown download; no script ran |
| 1. Shown in the page | the same pictures, sound and video load and play |

Not checked: the desktop app's window (this machine's policy forbids remote debugging; its code is covered by `app/src-tauri/tests/remote.rs`), a stored file over 25 MB, replacing and deleting an artifact by hand (covered by tests), a live provider, and a `cross` build.
