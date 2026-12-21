import { Fragment, useState } from "react";
import { RotateIcon } from "./Icons";

const prefixes = [
  ["2001", "0db8", "7f3a", "9c10"],
  ["2001", "0db8", "2e04", "61b8"],
  ["2001", "0db8", "b51f", "0a72"],
];

export function PrefixDemo() {
  const [index, setIndex] = useState(0);
  const [rotation, setRotation] = useState(0);
  const [announcement, setAnnouncement] = useState("");

  const prefix = prefixes[index];

  function rotate() {
    const next = (index + 1) % prefixes.length;
    setIndex(next);
    setRotation((value) => value + 1);
    setAnnouncement(`Prefix changed to ${prefixes[next].join(":")}::/64`);
  }

  return (
    <div className="readout" role="group" aria-labelledby="readout-title">
      <div className="readout-head">
        <h2 className="readout-title" id="readout-title">
          WARP egress
        </h2>
        <span className="readout-status">
          <span className="status-dot" aria-hidden="true" />
          connected
        </span>
      </div>

      <div className="address" aria-hidden="true">
        {prefix.map((hextet, position) => (
          <Fragment key={`${rotation}-${position}`}>
            <span className="hextet" style={{ animationDelay: `${position * 35}ms` }}>
              {hextet}
            </span>
            {position < prefix.length - 1 && <span className="sep">:</span>}
          </Fragment>
        ))}
        <span className="suffix">::/64</span>
      </div>
      <p className="sr-only" aria-live="polite">
        {announcement}
      </p>

      <div className="bit-scale" aria-hidden="true">
        {Array.from({ length: 8 }, (_, cell) => (
          <span key={cell} className={cell < 4 ? "is-prefix" : "is-interface"} />
        ))}
      </div>
      <div className="scale-legend" aria-hidden="true">
        <span>network prefix / 64</span>
        <span>interface id / 64</span>
      </div>

      <div className="readout-actions">
        <button type="button" className="rotate-button" onClick={rotate}>
          <RotateIcon />
          Try a rotation
        </button>
        <span className="readout-hint">documentation range</span>
      </div>

      <p className="readout-note">
        Illustration using the IPv6 documentation range. Real prefixes come from{" "}
        <code>warp-cli</code>.
      </p>
    </div>
  );
}
