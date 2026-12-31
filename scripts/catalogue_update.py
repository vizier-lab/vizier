#!/usr/bin/env python3
"""Refresh the bundled catalogue seeds in crates/vizier-core/assets/catalogue/.

- `api.json` + `meta.json` + `logos/` come from models.dev (spec 015).
- `openrouter_media.json` comes from OpenRouter's three public media model lists (spec 028).
- `openrouter_models.json` and `venice.json` are those providers' own published price lists, one
  catalogue source each (spec 068, `specs/068-catalogue-sources/contracts/seeds.md`).

`--provider-lists` refreshes only the last two, leaving models.dev's seed and the logos alone.

Standard library only; run as `python3 -I scripts/catalogue_update.py` (or `just
catalogue-update`). The release workflow runs it with `--keep-on-failure`, so an upstream
outage keeps the committed snapshots and warns instead of blocking a release.

See specs/015-provider-catalog/contracts/catalogue-snapshot.md and
specs/028-openrouter-media-provider/contracts/openrouter-media.md §5.
"""

import argparse
import concurrent.futures
import datetime
import json
import os
import sys
import urllib.error
import urllib.request

SOURCE_URL = "https://models.dev/api.json"
LOGO_URL = "https://models.dev/logos/{}.svg"
FALLBACK_LOGO_ID = "__none__"
USER_AGENT = "vizier-catalogue-update/1"
TIMEOUT = 60

# OpenRouter's per-capability media lists (spec 028, research R6). Public as of 2026-10-24.
MEDIA_URLS = {
    "speech": "https://openrouter.ai/api/v1/models?output_modalities=speech",
    "transcription": "https://openrouter.ai/api/v1/models?output_modalities=transcription",
    "image": "https://openrouter.ai/api/v1/images/models",
}
MEDIA_SCHEMA = 1

# Providers' own price lists (spec 068). All public, no key.
OPENROUTER_MODELS_URL = "https://openrouter.ai/api/v1/models"
OPENROUTER_ENDPOINTS_URL = "https://openrouter.ai/api/v1/images/models/{}/endpoints"
VENICE_URL = "https://api.venice.ai/api/v1/models?type={}"
VENICE_TYPES = ("text", "image", "tts", "inpaint")
PROVIDER_LIST_SCHEMA = 1
# The fields kept per OpenRouter model, and per Venice model (`contracts/seeds.md`).
OPENROUTER_FIELDS = (
    "id",
    "name",
    "context_length",
    "architecture",
    "pricing",
    "top_provider",
    "supported_parameters",
    "expiration_date",
)
VENICE_FIELDS = ("id", "type", "context_length", "model_spec")
VENICE_SPEC_FIELDS = (
    "name",
    "availableContextTokens",
    "maxCompletionTokens",
    "capabilities",
    "pricing",
    "deprecation",
)
# A defensive cap, matching `crates/vizier-core/src/catalogue/media.rs`.
MEDIA_MAX = 2000

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT_DIR = os.path.join(ROOT, "crates", "vizier-core", "assets", "catalogue")
LOGO_DIR = os.path.join(OUT_DIR, "logos")

PROVIDER_FIELDS = ("id", "name", "env", "npm", "api", "doc", "models")
MODEL_FIELDS = (
    "id",
    "name",
    "family",
    "attachment",
    "reasoning",
    "tool_call",
    "temperature",
    "knowledge",
    "release_date",
    "last_updated",
    "modalities",
    "limit",
    "cost",
    "status",
    "canonical_model_id",
    "provider",
    "reasoning_options",
    "interleaved",
)

# The `npm` hints vizier can speak (research R2). Kept in step with
# `crates/vizier-core/src/catalogue/data.rs::dialect_for_npm`.
SUPPORTED_NPM = {
    "@ai-sdk/openai-compatible",
    "@openrouter/ai-sdk-provider",
    "@ai-sdk/groq",
    "@ai-sdk/mistral",
    "@ai-sdk/xai",
    "@ai-sdk/togetherai",
    "@ai-sdk/deepinfra",
    "@ai-sdk/cerebras",
    "@ai-sdk/perplexity",
    "@ai-sdk/cohere",
    "@ai-sdk/openai",
    "@ai-sdk/anthropic",
    "@ai-sdk/google",
    "@ai-sdk/azure",
}


class UpdateError(Exception):
    pass


def fetch(url):
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=TIMEOUT) as resp:
        return resp.status, dict(resp.headers), resp.read()


def trim(raw):
    out = {}
    for pid, provider in raw.items():
        if not isinstance(provider, dict):
            continue
        p = {k: provider[k] for k in PROVIDER_FIELDS if k in provider}
        models = {}
        for mid, model in (provider.get("models") or {}).items():
            if isinstance(model, dict):
                models[mid] = {k: model[k] for k in MODEL_FIELDS if k in model}
        p["models"] = models
        out[pid] = p
    return out


def validate(data, current):
    if not isinstance(data, dict) or not data:
        raise UpdateError("catalogue is empty or not an object")
    if not any(p.get("npm") in SUPPORTED_NPM for p in data.values()):
        raise UpdateError("catalogue has no provider with a supported dialect")
    if current and len(data) < len(current) * 0.5:
        raise UpdateError(
            f"catalogue shrank from {len(current)} to {len(data)} providers"
        )


def utc_now():
    """An RFC 3339 UTC timestamp without microseconds."""
    return (
        datetime.datetime.now(datetime.timezone.utc)
        .replace(microsecond=0)
        .isoformat()
        .replace("+00:00", "Z")
    )


def strings(value):
    """A JSON array's non-empty strings, trimmed, without duplicates, order preserved."""
    if not isinstance(value, list):
        return []
    out = []
    for item in value:
        if isinstance(item, str):
            item = item.strip()
            if item and item not in out:
                out.append(item)
    return out


def enum_values(param):
    """A `supported_parameters` entry's `values`, only when it is an enum."""
    if not isinstance(param, dict) or param.get("type") != "enum":
        return []
    return strings(param.get("values"))


def media_entry(capability, row):
    """One OpenRouter media model in the seed shape, or None when it has no usable id."""
    if not isinstance(row, dict):
        return None
    mid = row.get("id")
    if not isinstance(mid, str) or not mid.strip():
        return None
    mid = mid.strip()
    name = row.get("name")
    name = name.strip() if isinstance(name, str) and name.strip() else mid
    entry = {"id": mid, "name": name}
    if capability == "speech":
        entry["voices"] = strings(row.get("supported_voices"))
    if capability == "image":
        params = row.get("supported_parameters")
        params = params if isinstance(params, dict) else {}
        entry["aspect_ratios"] = enum_values(params.get("aspect_ratio"))
        entry["resolutions"] = enum_values(params.get("resolution"))
    return entry


def normalize_media(capability, raw):
    data = raw.get("data") if isinstance(raw, dict) else None
    if not isinstance(data, list):
        raise UpdateError(f"the {capability} list has no data array")
    out, seen = [], set()
    for row in data:
        entry = media_entry(capability, row)
        if entry is None or entry["id"] in seen:
            continue
        seen.add(entry["id"])
        out.append(entry)
        if len(out) >= MEDIA_MAX:
            break
    if not out:
        raise UpdateError(f"the {capability} list has no usable models")
    return out


def fetch_media():
    """The three OpenRouter media lists, normalized to the seed shape."""
    lists = {}
    for capability, url in MEDIA_URLS.items():
        status, _, body = fetch(url)
        if status != 200:
            raise UpdateError(f"{url} returned {status}")
        try:
            raw = json.loads(body)
        except ValueError as e:
            raise UpdateError(f"the {capability} list is not valid JSON: {e}") from e
        lists[capability] = normalize_media(capability, raw)
    return {
        "schema": MEDIA_SCHEMA,
        "fetched_at": utc_now(),
        "speech": lists["speech"],
        "transcription": lists["transcription"],
        "image": lists["image"],
    }


def get_json(url, what):
    status, _, body = fetch(url)
    if status != 200:
        raise UpdateError(f"{url} returned {status}")
    try:
        return json.loads(body)
    except ValueError as e:
        raise UpdateError(f"{what} is not valid JSON: {e}") from e


def data_rows(raw, what):
    data = raw.get("data") if isinstance(raw, dict) else None
    if not isinstance(data, list) or not data:
        raise UpdateError(f"{what} has no data array")
    return [row for row in data if isinstance(row, dict) and isinstance(row.get("id"), str)]


def keep(row, fields):
    return {k: row[k] for k in fields if k in row}


def image_endpoint_pricing(model_id):
    """The pricing list of the model's first endpoint (OpenRouter's default route), or None.

    Endpoints price in different units (per image, per token, per megapixel), so "cheapest" has
    no meaning across them; the first one is what a request without a provider preference uses.
    """
    try:
        raw = get_json(OPENROUTER_ENDPOINTS_URL.format(model_id), f"{model_id} endpoints")
    except Exception:  # noqa: BLE001 - one model's price is missing, the rest still ship
        return None
    endpoints = raw.get("endpoints") if isinstance(raw, dict) else None
    for ep in endpoints if isinstance(endpoints, list) else []:
        pricing = ep.get("pricing") if isinstance(ep, dict) else None
        if isinstance(pricing, list) and pricing:
            return pricing
    return None


def fetch_openrouter_models():
    """OpenRouter's text and audio models with prices, its speech and transcription lists' prices,
    and each image model's cheapest endpoint price."""
    models = [keep(r, OPENROUTER_FIELDS) for r in data_rows(get_json(OPENROUTER_MODELS_URL, "the OpenRouter list"), "the OpenRouter list")]
    out = {"schema": PROVIDER_LIST_SCHEMA, "fetched_at": utc_now(), "models": models}
    for capability in ("speech", "transcription"):
        rows = data_rows(get_json(MEDIA_URLS[capability], f"the {capability} list"), f"the {capability} list")
        out[capability] = [keep(r, ("id", "name", "pricing")) for r in rows]
    images = data_rows(get_json(MEDIA_URLS["image"], "the image list"), "the image list")
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        prices = list(pool.map(lambda r: image_endpoint_pricing(r["id"]), images))
    out["image"] = [
        {"id": r["id"], "name": r.get("name", r["id"]), "pricing": p}
        for r, p in zip(images, prices)
        if p is not None
    ]
    if not models:
        raise UpdateError("the OpenRouter list has no models")
    return out


def fetch_venice():
    """Venice's text, image and speech lists with their prices."""
    out = {"schema": PROVIDER_LIST_SCHEMA, "fetched_at": utc_now()}
    for kind in VENICE_TYPES:
        rows = data_rows(get_json(VENICE_URL.format(kind), f"Venice's {kind} list"), f"Venice's {kind} list")
        trimmed = []
        for r in rows:
            row = keep(r, VENICE_FIELDS)
            spec = r.get("model_spec")
            if isinstance(spec, dict):
                row["model_spec"] = keep(spec, VENICE_SPEC_FIELDS)
            trimmed.append(row)
        out[kind] = trimmed
    return out


def write_list(name, data, arrays):
    """Write a provider list seed atomically, one model per line (small diffs)."""
    head = [k for k in data if k not in arrays]
    lines = ["{"] + [f"  {json.dumps(k)}: {json.dumps(data[k])}," for k in head]
    for i, key in enumerate(arrays):
        comma = "," if i < len(arrays) - 1 else ""
        rows = data.get(key, [])
        lines.append(f"  {json.dumps(key)}: [")
        for j, row in enumerate(rows):
            end = "," if j < len(rows) - 1 else ""
            lines.append("    " + json.dumps(row, ensure_ascii=False, sort_keys=True) + end)
        lines.append(f"  ]{comma}")
    lines.append("}")
    text = "\n".join(lines) + "\n"
    if json.loads(text) != data:
        raise UpdateError(f"rendered {name} does not round-trip")
    path = os.path.join(OUT_DIR, name)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        f.write(text)
    os.replace(tmp, path)
    return path


def update_provider_lists():
    """Fetch both provider lists before writing either, so a failure keeps both committed."""
    openrouter = fetch_openrouter_models()
    venice = fetch_venice()
    write_list("openrouter_models.json", openrouter, ["models", "speech", "transcription", "image"])
    write_list("venice.json", venice, list(VENICE_TYPES))
    counts = " / ".join(f"{k} {len(openrouter[k])}" for k in ("models", "speech", "transcription", "image"))
    vcounts = " / ".join(f"{k} {len(venice[k])}" for k in VENICE_TYPES)
    print(f"provider lists: openrouter {counts}; venice {vcounts}")


def write_media(media):
    """Write the media seed atomically (a temp file, then replace).

    One model per line, so git deltas and review diffs stay small (the same reason
    `render` exists for api.json).
    """
    lines = ["{", f'  "schema": {media["schema"]},', f'  "fetched_at": {json.dumps(media["fetched_at"])},']
    capabilities = ["speech", "transcription", "image"]
    for i, capability in enumerate(capabilities):
        comma = "," if i < len(capabilities) - 1 else ""
        lines.append(f'  "{capability}": [')
        entries = media[capability]
        for j, entry in enumerate(entries):
            end = "," if j < len(entries) - 1 else ""
            lines.append("    " + json.dumps(entry, ensure_ascii=False) + end)
        lines.append(f"  ]{comma}")
    lines.append("}")
    text = "\n".join(lines) + "\n"
    if json.loads(text) != media:
        raise UpdateError("rendered media seed does not round-trip")

    path = os.path.join(OUT_DIR, "openrouter_media.json")
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        f.write(text)
    os.replace(tmp, path)
    return path


def render(data):
    """Keys sorted, one model per line, so git deltas and review diffs stay small."""
    lines = ["{"]
    pids = sorted(data)
    for i, pid in enumerate(pids):
        provider = data[pid]
        head = {k: v for k, v in sorted(provider.items()) if k != "models"}
        head_json = json.dumps(head, sort_keys=True, ensure_ascii=False)[1:-1]
        sep = ", " if head_json else ""
        lines.append(f"{json.dumps(pid)}: {{{head_json}{sep}\"models\": {{")
        mids = sorted(provider.get("models", {}))
        for j, mid in enumerate(mids):
            model = json.dumps(provider["models"][mid], sort_keys=True, ensure_ascii=False)
            comma = "," if j < len(mids) - 1 else ""
            lines.append(f"  {json.dumps(mid)}: {model}{comma}")
        comma = "," if i < len(pids) - 1 else ""
        lines.append(f"}}}}{comma}")
    lines.append("}")
    text = "\n".join(lines) + "\n"
    if json.loads(text) != data:
        raise UpdateError("rendered catalogue does not round-trip")
    return text


def logo_ids(data):
    ids = set(data)
    for provider in data.values():
        for model in provider.get("models", {}).values():
            canonical = model.get("canonical_model_id")
            if isinstance(canonical, str) and "/" in canonical:
                ids.add(canonical.split("/", 1)[0])
    return sorted(ids)


def fetch_logos(ids):
    """Returns ({id: svg bytes}, [ids without a logo], [ids that failed])."""
    _, _, fallback = fetch(LOGO_URL.format(FALLBACK_LOGO_ID))
    logos, no_logo, failed = {}, [], []

    def one(lid):
        try:
            status, _, body = fetch(LOGO_URL.format(lid))
            return lid, status, body
        except urllib.error.HTTPError as e:
            return lid, e.code, None
        except Exception:  # noqa: BLE001 - a failed logo keeps its committed file
            return lid, None, None

    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
        for lid, status, body in pool.map(one, ids):
            if status == 200 and body is not None:
                if body == fallback:
                    no_logo.append(lid)
                else:
                    logos[lid] = body
            elif status == 404:
                no_logo.append(lid)
            else:
                failed.append(lid)
    return logos, sorted(no_logo), failed


def snapshot_age():
    try:
        with open(os.path.join(OUT_DIR, "meta.json")) as f:
            fetched = json.load(f)["fetched_at"]
        when = datetime.datetime.fromisoformat(fetched.replace("Z", "+00:00"))
        age = datetime.datetime.now(datetime.timezone.utc) - when
        return f"{fetched} ({age.days} days old)"
    except Exception:  # noqa: BLE001
        return "unknown (no committed snapshot)"


def load_current():
    try:
        with open(os.path.join(OUT_DIR, "api.json")) as f:
            return json.load(f)
    except FileNotFoundError:
        return None


def update():
    status, headers, body = fetch(SOURCE_URL)
    if status != 200:
        raise UpdateError(f"{SOURCE_URL} returned {status}")
    try:
        raw = json.loads(body)
    except ValueError as e:
        raise UpdateError(f"catalogue is not valid JSON: {e}") from e

    data = trim(raw)
    validate(data, load_current())

    # Every seed is fetched before any is written: a failure leaves the committed files in place
    # rather than shipping a half-refreshed set.
    media = fetch_media()
    openrouter = fetch_openrouter_models()
    venice = fetch_venice()

    ids = logo_ids(data)
    logos, no_logo, failed = fetch_logos(ids)

    os.makedirs(LOGO_DIR, exist_ok=True)
    write_media(media)
    write_list("openrouter_models.json", openrouter, ["models", "speech", "transcription", "image"])
    write_list("venice.json", venice, list(VENICE_TYPES))
    with open(os.path.join(OUT_DIR, "api.json"), "w", encoding="utf-8") as f:
        f.write(render(data))

    for lid, svg in logos.items():
        with open(os.path.join(LOGO_DIR, f"{lid}.svg"), "wb") as f:
            f.write(svg)
    keep = set(logos) | set(failed)
    for name in os.listdir(LOGO_DIR):
        lid = name[: -len(".svg")] if name.endswith(".svg") else None
        if lid is not None and lid not in keep:
            os.remove(os.path.join(LOGO_DIR, name))

    headers = {k.lower(): v for k, v in headers.items()}
    model_count = sum(len(p.get("models", {})) for p in data.values())
    media_counts = " / ".join(f"{k} {len(v)}" for k, v in media.items() if isinstance(v, list))
    meta = {
        "schema": 1,
        "source_url": SOURCE_URL,
        "fetched_at": utc_now(),
        "etag": headers.get("etag"),
        "providers": len(data),
        "models": model_count,
        "no_logo": no_logo,
    }
    with open(os.path.join(OUT_DIR, "meta.json"), "w", encoding="utf-8") as f:
        json.dump(meta, f, indent=2, sort_keys=True)
        f.write("\n")

    size = sum(
        os.path.getsize(os.path.join(dp, fn))
        for dp, _, fns in os.walk(OUT_DIR)
        for fn in fns
    )
    print(
        f"catalogue: {len(data)} providers, {model_count} models; "
        f"{len(logos)} logos, {len(no_logo)} without a logo, {len(failed)} failed; "
        f"media: {media_counts}; "
        f"{size / 1024:.0f} KiB in crates/vizier-core/assets/catalogue"
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--keep-on-failure",
        action="store_true",
        help="on any error, warn, keep the committed snapshot and exit 0 (release use)",
    )
    parser.add_argument(
        "--provider-lists",
        action="store_true",
        help="refresh only the providers' own price lists (OpenRouter, Venice)",
    )
    args = parser.parse_args()
    try:
        update_provider_lists() if args.provider_lists else update()
    except Exception as e:  # noqa: BLE001
        if args.keep_on_failure:
            print(f"::warning::catalogue update failed, keeping the committed snapshot: {e}")
            print(f"committed snapshot fetched at {snapshot_age()}")
            summary = os.environ.get("GITHUB_STEP_SUMMARY")
            if summary:
                with open(summary, "a") as f:
                    f.write(
                        f"- Model catalogue not refreshed ({e}); shipping the snapshot "
                        f"fetched at {snapshot_age()}\n"
                    )
            return 0
        print(f"catalogue update failed: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
