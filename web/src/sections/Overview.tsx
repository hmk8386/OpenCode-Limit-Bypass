import { ArrowRightIcon } from "../components/Icons";

export function Overview() {
  return (
    <section className="section overview" id="why" aria-labelledby="overview-title">
      <div className="shell">
        <div className="split-head">
          <h2 id="overview-title">
            Two locks,
            <br />
            one command.
          </h2>
          <div className="section-copy">
            <p className="lede">
              When OpenCode&apos;s free limit trips, two things stand in the way: the
              lockout recorded by the client, and the network identity your requests
              arrive from.
            </p>
            <p>
              opc-bypass handles both. It clears the known free-limit rows in the
              client&apos;s local SQLite store, rotates the WARP /64 block, and restarts
              OpenCode so you can pick up where you left off.
            </p>
          </div>
        </div>

        <div className="diff" role="group" aria-label="What changes during a run">
          <div className="diff-col">
            <p className="diff-label">Before</p>
            <div className="diff-row">
              <span>Client</span>
              <strong>lockout recorded</strong>
            </div>
            <div className="diff-row">
              <span>Network</span>
              <strong>current /64</strong>
            </div>
          </div>
          <div className="diff-mark" aria-hidden="true">
            <ArrowRightIcon />
          </div>
          <div className="diff-col diff-after">
            <p className="diff-label">After</p>
            <div className="diff-row">
              <span>Client</span>
              <strong>known rows cleared</strong>
            </div>
            <div className="diff-row">
              <span>Network</span>
              <strong>different /64</strong>
            </div>
          </div>
        </div>
        <p className="diff-note">
          The database change is limited to five known keys. Nothing else is touched.
        </p>
      </div>
    </section>
  );
}
