# 076 mockups

## T047: the one-time notices

Open [`mockups.html`](mockups.html) for both options in light and dark, drawn with the token values from `design/src/tokens/tokens.css`. Both notices sit at the top of the app, where `RuntimeBanner` and `UpdateBanner` are shown (`webui/app/root.tsx`). Each shows once and closes for good on its close button, on Escape or on "Got it".

**Option A (recommended)**: a new neutral `notice` tone on `Banner`, and an `onDismiss` prop that draws the close button. The sandbox notice uses the amber colours the offline tone already has.

```
┌──────────────────────────────────────────────────────────────────────────┐
│ ● Agents need to sign in to sites again                   Got it    ✕  │
│   Vizier's browser is now Chromium, and sign-ins kept by the old one     │
│   were removed. An agent asks you when a site needs one.                 │
└──────────────────────────────────────────────────────────────────────────┘
┌──────────────────────────────────────────────────────────────────────────┐  amber
│ ● The agent's browser runs without a sandbox on this computer  Got it ✕ │
│   Pages your agents open are not walled off from your files as well as   │
│   in Chrome. How to turn the sandbox on                                  │
└──────────────────────────────────────────────────────────────────────────┘
```

**Option B**: existing tones only. The sign-in notice borrows the green "reconnected" look and loses its reason line, and neither has a visible close.

**Status**: waiting for approval. T050 starts after it.
