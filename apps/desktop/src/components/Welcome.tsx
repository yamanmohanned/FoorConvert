import { FilePlus2, FolderOpen } from "lucide-react";

import { useStore } from "../store";
import { Wordmark } from "./TopBar";

export function Welcome() {
  const importFile = useStore((s) => s.importFile);
  const openProject = useStore((s) => s.openProject);
  const openRecent = useStore((s) => s.openRecent);
  const recent = useStore((s) => s.recent);
  return (
    <main className="welcome">
      <div className="welcome-sheet">
        {/* The product's transformation, drawn: a scanned line becomes measured geometry. */}
        <svg viewBox="0 0 520 250" role="img" aria-label="A sketched floor plan turning into editable geometry">
          <g className="scan">
            <path d="M22 34 L252 31 L254 214 L20 217 Z M31 43 L31 207 L243 206 L243 41 Z" />
            <path d="M134 42 L136 118 M136 162 L135 207 M135 118 A44 44 0 0 1 179 162 L136 162" />
          </g>
          <g className="vector">
            <path d="M268 32 H498 V216 H268 Z M277 41 V207 H489 V41 Z" />
            <path d="M380 41 V118 M380 162 V207 M389 41 V118 M389 162 V207 M380 118 H389 M380 162 H389" />
            <path d="M389 162 H433 A44 44 0 0 0 389 118" />
            {[[268, 32], [498, 32], [498, 216], [268, 216], [380, 118], [380, 162]].map(([x, y]) => (
              <rect key={`${x},${y}`} x={x - 3} y={y - 3} width="6" height="6" />
            ))}
          </g>
          <path className="divider" d="M260 8V242" />
        </svg>
        <div>
          <Wordmark />
          <h1>From static plans to editable geometry.</h1>
          <p>Drop a floor plan here, paste one, or choose a file. PNG, JPEG, TIFF, BMP and PDF are supported. Your files stay on this computer.</p>
          <div className="row">
            <button type="button" className="primary" onClick={() => importFile()}>
              <FilePlus2 size={16} /> Import floor plan
            </button>
            <button type="button" onClick={() => openProject()}>
              <FolderOpen size={16} /> Open project
            </button>
          </div>
          {recent.length > 0 && (
            <section className="recent" aria-labelledby="recent-heading">
              <h2 id="recent-heading">Recent projects</h2>
              <ul>
                {recent.map((r) => (
                  <li key={r.path}>
                    <button type="button" title={r.path} onClick={() => openRecent(r.path)}>
                      <span>{r.name}</span>
                      <time className="num">{new Date(r.opened * 1000).toLocaleDateString("en-GB")}</time>
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          )}
        </div>
      </div>
    </main>
  );
}
