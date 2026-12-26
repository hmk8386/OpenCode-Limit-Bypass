import { ArrowRightIcon } from "../components/Icons";

const lockoutKeys = [
  "free-limit",
  "go-upsell",
  "free_usage_limit",
  "usage_limit",
  "quota_exceeded",
];

export function Features() {
  return (
    <section className="section features" id="features" aria-labelledby="features-title">
      <div className="shell">
        <div className="features-head">
          <h2 id="features-title">
            Details that matter
            <br />
            when you are stuck.
          </h2>
          <p>
            Client detection, a narrow database change, and a rotation that retries
            before it quits.
          </p>
        </div>

        <div className="feature-grid">
          <article className="feature feature-wide">
            <h3>Knows which OpenCode is running</h3>
            <p>
              Desktop, CLI, or both. Desktop wins when both are open. Before closing the
              CLI, it remembers the newest session from OpenCode&apos;s database and
              reopens that exact session afterward.
            </p>
            <div className="detect" role="group" aria-label="Client detection precedence">
              <div className="detect-row">
                <span>Desktop running</span>
                <strong>use Desktop</strong>
              </div>
              <div className="detect-row">
                <span>CLI only</span>
                <strong>use CLI</strong>
              </div>
              <div className="detect-row">
                <span>Neither</span>
                <strong className="is-muted">nothing to restart</strong>
              </div>
            </div>
          </article>

          <article className="feature feature-narrow">
            <h3>A narrow local state change</h3>
            <p>
              It removes five known keys from <code>drafts.sqlite</code>, plus matching
              limit keys from <code>kv.json</code> and the <code>kv</code> table. No table
              wipes, no schema changes, no account changes.
            </p>
            <div className="key-block">
              <p className="key-file">drafts.sqlite, kv.json, kv</p>
              <div className="key-list">
                {lockoutKeys.map((key) => (
                  <code key={key}>{key}</code>
                ))}
              </div>
            </div>
          </article>

          <article className="feature feature-narrow">
            <h3>Installs under your user profile</h3>
            <p>
              The binary goes into a user-level folder and onto your user PATH. Uninstall
              removes the folder and the PATH entry again.
            </p>
            <div className="path-box">
              <p className="path-label">binary</p>
              <code className="path-value">
                %LOCALAPPDATA%\opencode-unlimited\bin\opc-bypass.exe
              </code>
              <div className="path-actions">
                <span>
                  <code>install</code> adds it
                </span>
                <span>
                  <code>uninstall</code> removes it
                </span>
              </div>
            </div>
          </article>

          <article className="feature feature-wide">
            <h3>Probes before it accepts</h3>
            <p>
              Cloudflare does not always hand over a new block on the first try. The
              rotation escalates, skips rejected /64 prefixes, and probes OpenCode with a
              real message. Only a free-usage limit notice triggers another hop.
            </p>
            <div className="retry-track" role="group" aria-label="Rotation fallback sequence">
              <span className="retry-node">3 key rotations</span>
              <ArrowRightIcon className="retry-arrow" />
              <span className="retry-node">registration reset</span>
              <ArrowRightIcon className="retry-arrow" />
              <span className="retry-node">headless probe</span>
            </div>
          </article>
        </div>

        <div className="manual-strip">
          <h3>Manual by design.</h3>
          <p>
            No background keeper, no scheduled task. It rotates once and exits. WARP stays
            connected until you run <code>opc-bypass disconnect</code> or turn it off from
            the tray.
          </p>
        </div>
      </div>
    </section>
  );
}
