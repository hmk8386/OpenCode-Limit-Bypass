import type { ReactNode } from "react";

type Note = {
  title: string;
  body: ReactNode;
};

const notes: Note[] = [
  {
    title: "A new /64 is not guaranteed",
    body: (
      <>
        Cloudflare can return the same block. The tool reports it and exits with an
        error. Run <code>opc-bypass</code> again.
      </>
    ),
  },
  {
    title: "OpenCode will close",
    body: "The detected client is killed before the rotation and reopened afterward, even if rotation fails. Save your work first.",
  },
  {
    title: "WARP stays connected",
    body: (
      <>
        A run leaves the tunnel up. Run <code>opc-bypass disconnect</code> or turn WARP
        off from the hidden icons tray when you are done.
      </>
    ),
  },
  {
    title: "Local state only",
    body: (
      <>
        The database change is limited to five known keys in <code>drafts.sqlite</code>.
        It does not alter OpenCode&apos;s servers or your account.
      </>
    ),
  },
];

export function Notes() {
  return (
    <section className="section notes" id="notes" aria-labelledby="notes-title">
      <div className="shell notes-grid">
        <div className="notes-intro">
          <h2 id="notes-title">
            Before you
            <br />
            run it.
          </h2>
          <p>
            The tool is deliberately narrow. These are the edges worth knowing about
            before the first run.
          </p>
        </div>

        <div className="notes-list">
          {notes.map((note) => (
            <article className="note" key={note.title}>
              <h3>{note.title}</h3>
              <p>{note.body}</p>
            </article>
          ))}
        </div>
      </div>
    </section>
  );
}
