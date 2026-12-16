// The first-time guide: shown while the vault is empty, in the popup's Search
// view and the management window, so a new user sees what to do first. It
// goes away by itself with the first saved item (docs/SPEC.md, "First run").
import type { ReactNode } from "react";
import { Kbd } from "./Kbd";

/** The user's hotkeys, as Settings shows them ("Ctrl+Alt+K"). */
export interface Hotkeys {
  find: string;
  save: string;
  notes: string;
}

export function GettingStarted({ hotkeys, children }: { hotkeys: Hotkeys; children?: ReactNode }) {
  return (
    <section className="getting-started" aria-label="Get started">
      <h2>Get started</h2>
      <ol>
        <li>Select or copy something you keep looking up: a server IP, a command, an API key.</li>
        <li>
          Press <Keys combo={hotkeys.save} />, type a name like <code>home.router.ip</code> and
          press <Kbd>↵</Kbd>.
        </li>
        <li>
          Later, press <Keys combo={hotkeys.find} /> and type a few letters of any part, in any
          order: <code>router ip</code> or <code>ip rout</code>.{" "}
          <Kbd>↵</Kbd> copies it.
        </li>
      </ol>
      <p>
        Anything without a name goes in Notes: <Keys combo={hotkeys.notes} />.
      </p>
      {children}
    </section>
  );
}

/** "Ctrl+Alt+K" as three keys. */
function Keys({ combo }: { combo: string }) {
  return (
    <span className="keys">
      {combo.split("+").map((key, i) => (
        <Kbd key={i}>{key}</Kbd>
      ))}
    </span>
  );
}
