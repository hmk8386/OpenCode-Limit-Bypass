import { CopyButton } from "../components/CopyButton";
import { GitHubIcon } from "../components/Icons";
import { links } from "../links";

export function FinalCta() {
  return (
    <section className="cta" aria-labelledby="cta-title">
      <div className="shell cta-grid">
        <div>
          <h2 id="cta-title">
            Back to a
            <br />
            fresh /64.
          </h2>
          <p className="cta-copy">
            Install once. Run it when the client locks up. Disconnect WARP when you are
            done.
          </p>
          <div className="cta-actions">
            <a className="button button-light" href="#install">
              Install on Windows
            </a>
            <a className="cta-link" href={links.repo} target="_blank" rel="noreferrer">
              <GitHubIcon />
              View source
            </a>
          </div>
        </div>

        <div className="cta-panel">
          <p className="cta-panel-label">after install</p>
          <div className="cta-command">
            <code>opc-bypass</code>
            <CopyButton value="opc-bypass" label="opc-bypass" compact />
          </div>
          <p className="cta-panel-note">
            One foreground command. No keeper, no scheduled task, no background service.
          </p>
        </div>
      </div>
    </section>
  );
}
