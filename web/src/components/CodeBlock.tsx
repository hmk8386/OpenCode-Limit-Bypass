import { CopyButton } from "./CopyButton";

type CodeBlockProps = {
  code: string;
  label: string;
  copyLabel: string;
};

export function CodeBlock({ code, label, copyLabel }: CodeBlockProps) {
  return (
    <figure className="code-block">
      <figcaption className="code-head">
        <span>{label}</span>
        <CopyButton value={code} label={copyLabel} />
      </figcaption>
      <pre className="code-body">
        <code>{code}</code>
      </pre>
    </figure>
  );
}
