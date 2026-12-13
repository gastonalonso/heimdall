import { formatClock, type PlayheadActivity } from "../timeline";

export function TimelineActivityRow({ activity }: { activity: PlayheadActivity }) {
  return (
    <section className="panel timeline-activity" aria-live="polite">
      <header className="panel-head">
        <h3>At playhead</h3>
        {activity.inFlightTools.length > 0 ? (
          <span className="timeline-activity-badge in-flight">
            {activity.inFlightTools.length} in flight
          </span>
        ) : null}
      </header>
      <div className="timeline-activity-body">
        <p className="timeline-activity-headline">{activity.headline}</p>
        {activity.subline ? <p className="timeline-activity-sub">{activity.subline}</p> : null}
        {activity.recent.length > 1 ? (
          <ul className="timeline-activity-recent">
            {activity.recent.slice(0, 5).map((item, i) => (
              <li key={`${item.kind}-${item.timestampMs}-${i}`}>
                <span className={`timeline-dot ${item.kind}`} aria-hidden />
                <span className="timeline-activity-kind">{item.kind.replace("_", " ")}</span>
                <time>{formatClock(item.timestampMs)}</time>
                <span className="timeline-activity-text">{item.summary}</span>
              </li>
            ))}
          </ul>
        ) : null}
      </div>
    </section>
  );
}