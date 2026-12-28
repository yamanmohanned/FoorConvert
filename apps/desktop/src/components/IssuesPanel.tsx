import { AlertTriangle, Info, OctagonAlert } from "lucide-react";
import { useState } from "react";

import { useStore } from "../store";
import type { Issue, Severity } from "../types";

const ICONS: Record<Severity, typeof Info> = { error: OctagonAlert, warning: AlertTriangle, info: Info };

export function IssuesPanel() {
  const doc = useStore((s) => s.doc)!;
  const run = useStore((s) => s.run);
  const [showDecided, setShowDecided] = useState(false);
  const open = doc.issues.filter((i) => !i.decision);
  const decided = doc.issues.length - open.length;
  const shown = showDecided ? doc.issues : open;

  const go = (issue: Issue) => {
    const s = useStore.getState();
    s.setTool("select");
    s.select(issue.entities);
    if (issue.location) s.focusOn(issue.location);
  };

  return (
    <section className="issues" aria-label="Quality inspector">
      <h2>
        Inspector
        <span className="counts num">
          <b data-severity="error">{doc.summary.errors} {doc.summary.errors === 1 ? "error" : "errors"}</b>
          <b data-severity="warning">{doc.summary.warnings} {doc.summary.warnings === 1 ? "warning" : "warnings"}</b>
        </span>
      </h2>
      {shown.length === 0 && <p className="empty">No open findings. Compare the geometry with the source before export.</p>}
      <ul>
        {shown.slice(0, 200).map((issue) => {
          const Icon = ICONS[issue.severity];
          const decide = (decision: Issue["decision"]) => run({ type: "decide_issue", key: issue.key, decision });
          return (
            <li key={issue.key} data-severity={issue.severity} data-decided={!!issue.decision}>
              <button type="button" className="finding" onClick={() => go(issue)}>
                <Icon size={14} aria-label={issue.severity} />
                <span>{issue.message}</span>
              </button>
              <div>
                {issue.decision ? (
                  <button type="button" className="link" onClick={() => decide(null)}>
                    Reopen ({issue.decision})
                  </button>
                ) : (
                  <>
                    <button type="button" className="link" onClick={() => decide("confirmed")} title="It is a real problem that stays recorded">
                      Confirm
                    </button>
                    <button type="button" className="link" onClick={() => decide("dismissed")} title="It is not a problem">
                      Dismiss
                    </button>
                  </>
                )}
              </div>
            </li>
          );
        })}
      </ul>
      {decided > 0 && (
        <button type="button" className="link" onClick={() => setShowDecided(!showDecided)}>
          {showDecided ? "Hide decided findings" : `Show ${decided} decided`}
        </button>
      )}
    </section>
  );
}
