import { PrefixDemo } from "../components/PrefixDemo";
import { GitHubIcon } from "../components/Icons";
import { links } from "../links";

export function Hero() {
  return (
    <section className="hero" aria-labelledby="hero-title">
      <div className="shell hero-grid">
        <div className="hero-copy">
          <h1 id="hero-title">
            A fresh <span className="h1-mono">/64</span>,<br />
            one command away.
          </h1>
          <p className="hero-sub">
            opc-bypass rotates the Cloudflare WARP IPv6 prefix OpenCode sees, clears the
            client&apos;s local free-limit rows, probes for a real reply, and reopens your
            remembered session. Native Rust, built for Windows.
          </p>
          <div className="hero-actions">
            <a className="button" href="#install">
              Install on Windows
            </a>
            <a className="text-link" href={links.repo} target="_blank" rel="noreferrer">
              <GitHubIcon />
              View source
            </a>
          </div>
          <p className="hero-note">
            If OpenCode is running, it is closed and reopened around the rotation.
          </p>
        </div>

        <div className="hero-visual">
          <PrefixDemo />
        </div>
      </div>
    </section>
  );
}
