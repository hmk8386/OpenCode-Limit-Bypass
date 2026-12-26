const steps = [
  {
    title: "Checks the dependencies",
    body: "Finds warp-cli.exe and curl.exe. If either is missing, it lists what is absent and offers to install it with winget. Decline and nothing closes.",
    detail: ["Cloudflare.Warp", "cURL.cURL"],
    core: false,
  },
  {
    title: "Finds the client and remembers the session",
    body: "Looks for OpenCode Desktop and the CLI, with Desktop taking priority. Before closing the CLI, it saves the newest session id from OpenCode's SQLite database.",
    detail: ["opencode_client.json", "original_session.json"],
    core: false,
  },
  {
    title: "Closes OpenCode, then rotates",
    body: "Stops the detected client, rotates the WARP keys and reconnects, then checks the egress IPv6 /64 and IPv4. It tries up to three key rotations before a full registration reset, skipping /64 prefixes already rejected by the probe.",
    detail: ["warp-cli tunnel rotate-keys", "registration delete"],
    core: true,
  },
  {
    title: "Clears the lockout rows",
    body: "Once a different prefix is confirmed, it deletes known free-limit keys from drafts.sqlite, kv.json, and the kv table. Only those keys are touched.",
    detail: ["drafts.sqlite", "kv.json", "kv"],
    core: false,
  },
  {
    title: "Probes, reopens, and resumes",
    body: "Runs a headless probe with IPv6 forced. Only a free-usage limit notice triggers another hop. After a reply, it reopens --session <id>, pastes a follow-up message, verifies it in the database, and shows how to turn WARP off later.",
    detail: ["opencode run", "opencode --session", "opc-bypass disconnect"],
    core: false,
  },
];

export function HowItWorks() {
  return (
    <section className="section section-dark how" id="how" aria-labelledby="how-title">
      <div className="shell how-grid">
        <div className="how-intro">
          <h2 id="how-title">
            What a run
            <br />
            actually does.
          </h2>
          <p>
            One foreground command. Five steps, in order. If a dependency is missing, it
            asks before installing anything.
          </p>
          <p className="how-note">No daemon. No scheduled task.</p>
        </div>

        <ol className="steps">
          {steps.map((step, index) => (
            <li className={`step ${step.core ? "step-core" : ""}`.trim()} key={step.title}>
              <span className="step-index" aria-hidden="true">
                {String(index + 1).padStart(2, "0")}
              </span>
              <div className="step-body">
                <h3>{step.title}</h3>
                <p>{step.body}</p>
                <p className="step-detail">
                  {step.detail.map((item) => (
                    <code key={item}>{item}</code>
                  ))}
                </p>
              </div>
            </li>
          ))}
        </ol>
      </div>
    </section>
  );
}
