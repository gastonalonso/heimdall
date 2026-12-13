import { DirectoryFilter } from "./DirectoryFilter";
import type { SessionSummary } from "../types";

export function SettingsView({
  sessions,
  unchecked,
  onToggle,
  onBack,
}: {
  sessions: SessionSummary[];
  unchecked: Set<string>;
  onToggle: (directory: string, checked: boolean) => void;
  onBack: () => void;
}) {
  return (
    <div className="settings">
      <header className="settings-hero">
        <button type="button" className="settings-back" onClick={onBack}>
          ← Sessions
        </button>
        <p className="eyebrow">Preferences</p>
        <h1>Settings</h1>
        <p className="settings-lead">
          Choose which project directories appear in the sidebar. Uncheck a folder to hide it and
          every nested path; re-check a parent to restore the subtree, except leaves you left
          unchecked. New directories stay visible by default.
        </p>
      </header>

      <section className="settings-section" aria-labelledby="settings-directories-heading">
        <header className="settings-section-head">
          <h2 id="settings-directories-heading">Directories</h2>
          <p>Collapsible path tree — filter Live and History by working directory.</p>
        </header>
        <DirectoryFilter sessions={sessions} unchecked={unchecked} onToggle={onToggle} />
      </section>
    </div>
  );
}
