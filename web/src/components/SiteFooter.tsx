import { links } from "../links";
import { ExternalIcon, Mark } from "./Icons";

export function SiteFooter() {
  return (
    <footer className="site-footer">
      <div className="shell">
        <div className="footer-grid">
          <div className="footer-brand">
            <a className="brand" href="#top" aria-label="opc-bypass home">
              <Mark />
              <span>opc-bypass</span>
            </a>
            <p>
              A Rust port of the OpenCode unlimited hop tool. Rotates the WARP /64 and
              clears the client-side lockout.
            </p>
          </div>

          <div className="footer-cols">
            <div>
              <h2>Project</h2>
              <a href={links.repo} target="_blank" rel="noreferrer">
                GitHub <ExternalIcon />
              </a>
              <a href={links.readme} target="_blank" rel="noreferrer">
                README <ExternalIcon />
              </a>
              <a href={links.releases} target="_blank" rel="noreferrer">
                Releases <ExternalIcon />
              </a>
              <a href={links.license} target="_blank" rel="noreferrer">
                License <ExternalIcon />
              </a>
            </div>
            <div>
              <h2>Elsewhere</h2>
              <a href={links.original} target="_blank" rel="noreferrer">
                Original project <ExternalIcon />
              </a>
              <a href={links.warp} target="_blank" rel="noreferrer">
                Cloudflare WARP <ExternalIcon />
              </a>
              <a href={links.opencode} target="_blank" rel="noreferrer">
                OpenCode <ExternalIcon />
              </a>
            </div>
          </div>
        </div>

        <div className="footer-bottom">
          <span>MIT licensed</span>
          <span>Version 2.1.0</span>
          <span>Not affiliated with OpenCode or Cloudflare</span>
        </div>
      </div>
    </footer>
  );
}
