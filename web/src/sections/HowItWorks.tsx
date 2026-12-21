const steps = [
  {
    title: "Checks the dependencies",
    body: "Finds warp-cli.exe and curl.exe. If either is missing, it lists what is absent and offers to install it with winget. Decline and nothing closes.",
    detail: ["Cloudflare.Warp", "cURL.cURL"],
    core: false,
  },
  {
    title: "Finds the client you are using",
    body: "Looks for OpenCode Desktop and the CLI. If both are running, Desktop takes priority. The choice is saved for the next run.",
    detail: ["%LOCALAPPDATA%\\opencode-unlimited\\opencode_client.json"],
    core: false,
  },
  {
    title: "Closes OpenCode, then rotates",
    body: "Kills the detected client, rotates the WARP keys, disconnects and reconnects, then checks the egress address. It tries up to three key rotations before a full registration reset.",
    detail: ["warp-cli tunnel rotate-keys"],
    core: true,
  },
  {
    title: "Clears the lockout rows",
    body: "Once a different prefix is confirmed, it deletes the five known free-limit keys from drafts.sqlite. Only those keys are touched.",
    detail: ["drafts.sqlite"],
    core: false,
  },
  {
    title: "Reopens your client and reports",
    body: "Launches the same client it closed, even if rotation failed. When a new prefix is accepted, it prints the old and new /64, then shows how to turn WARP off later.",
    detail: ["opc-bypass disconnect"],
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
