import { CodeBlock } from "../components/CodeBlock";
import { CopyButton } from "../components/CopyButton";
import { ExternalIcon } from "../components/Icons";
import { links } from "../links";

const installCode = `git clone https://github.com/hmk8386/OpenCode-Limit-Bypass
cd OpenCode-Limit-Bypass
.\\install.ps1`;

const sourceCode = `cargo build --release
.\\target\\release\\opc-bypass.exe install`;

const commands = [
  { command: "opc-bypass", description: "Rotate, probe, and resume the session" },
  { command: "opc-bypass status", description: "Show WARP, egress IP, /64, and limit keys" },
  { command: "opc-bypass clear", description: "Only clear client-side limit state" },
  { command: "opc-bypass disconnect", description: "Turn WARP off" },
  { command: "opc-bypass --keep-client", description: "Rotate without closing OpenCode" },
  { command: "opc-bypass --help", description: "Show usage" },
  { command: "opc-bypass uninstall", description: "Remove the install and PATH entry" },
];

export function Install() {
  return (
    <section className="section section-install" id="install" aria-labelledby="install-title">
      <div className="shell install-grid">
        <div className="install-aside">
          <h2 id="install-title">
            Install on
            <br />
            Windows.
          </h2>
          <p>
            Run the installer from a clone of the repository. It builds with Cargo when
            available, otherwise downloads the latest release binary.
          </p>

          <dl className="specs">
            <div>
              <dt>System</dt>
              <dd>Windows</dd>
            </div>
            <div>
              <dt>Tunnel</dt>
              <dd>
                Cloudflare WARP, <code>warp-cli.exe</code>
              </dd>
            </div>
            <div>
              <dt>HTTP</dt>
              <dd>
                <code>curl.exe</code>, normally included with Windows
              </dd>
            </div>
            <div>
              <dt>Client</dt>
              <dd>OpenCode Desktop or CLI, optional</dd>
            </div>
            <div>
              <dt>Build</dt>
              <dd>Rust toolchain, source builds only</dd>
            </div>
            <div>
              <dt>Location</dt>
              <dd>
                <code>%LOCALAPPDATA%\opencode-unlimited</code>
              </dd>
            </div>
          </dl>
          <p className="spec-note">
            The tool switches WARP&apos;s tunnel protocol to WireGuard when needed. The
            installer can add WARP with winget if it is missing.
          </p>
          <a className="inline-link" href={links.releases} target="_blank" rel="noreferrer">
            Prebuilt releases
            <ExternalIcon />
          </a>
        </div>

        <div className="install-main">
          <div className="install-block">
            <div className="block-head">
              <h3>Automatic install</h3>
              <span className="block-meta">PowerShell</span>
            </div>
            <CodeBlock
              code={installCode}
              label="from the repository folder"
              copyLabel="install commands"
            />
            <p className="block-note">
              Open a new terminal afterward, then run <code>opc-bypass</code>. The script
              installs under your user profile and adds the command to your user PATH.
            </p>
          </div>

          <div className="install-block">
            <div className="block-head">
              <h3>Build from source</h3>
              <span className="block-meta">Cargo</span>
            </div>
            <CodeBlock
              code={sourceCode}
              label="requires the Rust toolchain"
              copyLabel="build commands"
            />
            <p className="block-note">
              The binary lands at <code>target\release\opc-bypass.exe</code>. If you
              already have a binary, run <code>.\opc-bypass.exe install</code> once.
            </p>
          </div>

          <div className="install-block">
            <div className="block-head">
              <h3>Everyday commands</h3>
              <span className="block-meta">after install</span>
            </div>
            <table className="commands">
              <caption className="sr-only">opc-bypass commands</caption>
              <thead>
                <tr>
                  <th scope="col">Command</th>
                  <th scope="col">What it does</th>
                  <th scope="col">
                    <span className="sr-only">Copy</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {commands.map((item) => (
                  <tr key={item.command}>
                    <td>
                      <code>{item.command}</code>
                    </td>
                    <td>{item.description}</td>
                    <td>
                      <CopyButton
                        value={item.command}
                        label={item.command}
                        compact
                        className="copy-button-table"
                      />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      </div>
    </section>
  );
}
