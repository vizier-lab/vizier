import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { MotionProvider, SigilProfilesProvider } from "../../src/index";
import "./mock.css";
import { Cards, go } from "./people";
import { PROFILES, Shell } from "./shell";
import { SCREENS } from "./screens";

const query = new URLSearchParams(location.search);
const framed = query.has("frame");
const html = document.documentElement;
html.dataset.theme = query.get("theme") ?? (matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark");
const here = () => (SCREENS[location.hash.slice(1)] ? location.hash.slice(1) : "u1");

function Mockup() {
  const [at, setAt] = useState(here);
  const [theme, setTheme] = useState(html.dataset.theme!);
  useEffect(() => {
    const moved = () => setAt(here());
    addEventListener("hashchange", moved);
    return () => removeEventListener("hashchange", moved);
  }, []);
  useEffect(() => { html.dataset.theme = theme; }, [theme]);
  const flip = () => setTheme((t) => (t === "dark" ? "light" : "dark"));
  const screen = SCREENS[at];
  if (framed) return <div className="flex h-dvh flex-col bg-panel text-fg">{screen.draw()}</div>;
  return (
    <div className="flex h-dvh flex-col bg-shell text-fg">
      <nav aria-label="Mockup screens" className="flex shrink-0 flex-col gap-4 border-b border-border px-16 py-8 type-small">
        <div className="flex flex-wrap gap-x-20 gap-y-2">
          {[...new Set(Object.values(SCREENS).map((s) => s.group))].map((g) => (
            <div key={g} className="flex flex-wrap items-center gap-2">
              <span className="pr-4 text-faint">{g}</span>
              {Object.entries(SCREENS).filter(([, s]) => s.group === g).map(([id, s]) => (
                <button key={id} type="button" aria-current={id === at || undefined} onClick={() => go(id)} className={`rounded-sm px-6 py-2 ${id === at ? "bg-raised text-fg" : "text-muted hover:text-fg"}`}>{s.tab}</button>
              ))}
            </div>
          ))}
        </div>
        <div className="flex items-start justify-between gap-16"><p className="text-muted">{screen.note}</p><button type="button" onClick={flip} className="shrink-0 text-muted hover:text-fg">{theme === "dark" ? "Light" : "Dark"} theme</button></div>
      </nav>
      <div className="stage relative min-h-0 flex-1">
        {screen.phone ? (
          <div className="grid place-items-center p-12">
            <iframe key={theme + at} title="On a phone" src={`${location.pathname}?frame&theme=${theme}#${at}`} className="h-full max-h-844 w-390 rounded-2xl border border-border-strong" />
          </div>
        ) : screen.bare ? <div key={at} className="flex">{screen.draw()}</div> : (
          <Shell at={at} onTheme={flip}>{screen.draw()}</Shell>
        )}
      </div>
    </div>
  );
}

createRoot(document.getElementById("root")!).render(
  <MotionProvider><SigilProfilesProvider profiles={PROFILES}><Cards><Mockup /></Cards></SigilProfilesProvider></MotionProvider>,
);
