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

1. Attach a photo over 2560 px and send `hello`. One file appears at `<workspace>/previews/uploads/<file_id>/screen`.
2. Send another message: that file's modification time does not change.
3. Send `tools`, then `list_session_files`, then `{}`: the size shown is the original's.
4. Live provider, marked as such: send a 20 MB photo to a Claude model and ask what it shows.

## 5. Uploads

1. `curl` a 26 MB file: `413`, `file_too_large`, the limit named, nothing stored. `GET $B/utils/capabilities` shows `max_upload_bytes`.
2. Restart with `--max-upload-mb 0`: the same file uploads and the field is null.
3. Send ten 25 MB files at once and watch the server's memory: it grows by less than 50 MB.
4. Upload with the base64 JSON body: still works.
5. In the composer, with the network throttled, follow the mockup: progress per file, "Saving…", cancel one, cancel all, stop the server mid-upload, send again. Only the failed file is sent again and the message goes once.
6. Desktop app, local engine: attach a 500 MB file. Progress moves, the app stays responsive, and memory stays far below the file's size.
