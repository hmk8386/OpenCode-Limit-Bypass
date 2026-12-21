import { useEffect, useRef, useState } from "react";
import { links } from "../links";
import { CloseIcon, GitHubIcon, Mark, MenuIcon } from "./Icons";

const navigation = [
  { href: "#how", label: "How it works" },
  { href: "#features", label: "Features" },
  { href: "#install", label: "Install" },
  { href: "#notes", label: "Notes" },
];

export function SiteHeader() {
  const [open, setOpen] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);
  const toggleRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) {
      return;
    }

    const handleKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setOpen(false);
        toggleRef.current?.focus();
      }
    };

    const handlePointer = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!menuRef.current?.contains(target) && !toggleRef.current?.contains(target)) {
        setOpen(false);
      }
    };

    document.addEventListener("keydown", handleKey);
    document.addEventListener("pointerdown", handlePointer);
    menuRef.current?.querySelector<HTMLAnchorElement>("a")?.focus();

    return () => {
      document.removeEventListener("keydown", handleKey);
      document.removeEventListener("pointerdown", handlePointer);
    };
  }, [open]);

  useEffect(() => {
    const handleResize = () => {
      if (window.innerWidth > 900) {
        setOpen(false);
      }
    };
    window.addEventListener("resize", handleResize);
    return () => window.removeEventListener("resize", handleResize);
  }, []);

  return (
    <header className="site-header">
      <div className="shell header-inner">
        <a className="brand" href="#top" aria-label="opc-bypass home">
          <Mark />
          <span>opc-bypass</span>
        </a>

        <nav className="desktop-nav" aria-label="Primary">
          {navigation.map((item) => (
            <a key={item.href} href={item.href}>
              {item.label}
            </a>
          ))}
        </nav>

        <div className="header-actions">
          <a
            className="github-link"
            href={links.repo}
            target="_blank"
            rel="noreferrer"
          >
            <GitHubIcon />
            GitHub
          </a>
          <a className="button button-small header-install" href="#install">
            Install
          </a>
          <button
            type="button"
            className="menu-toggle"
            aria-expanded={open}
            aria-controls="mobile-navigation"
            aria-label={open ? "Close navigation" : "Open navigation"}
            onClick={() => setOpen((value) => !value)}
            ref={toggleRef}
          >
            {open ? <CloseIcon /> : <MenuIcon />}
          </button>
        </div>
      </div>

      {open && (
        <div className="mobile-nav" id="mobile-navigation" ref={menuRef}>
          <nav className="shell mobile-nav-inner" aria-label="Primary">
            {navigation.map((item) => (
              <a key={item.href} href={item.href} onClick={() => setOpen(false)}>
                {item.label}
              </a>
            ))}
            <a
              className="mobile-github"
              href={links.repo}
              target="_blank"
              rel="noreferrer"
              onClick={() => setOpen(false)}
            >
              <GitHubIcon />
              GitHub repository
            </a>
            <a className="button mobile-install" href="#install" onClick={() => setOpen(false)}>
              Install on Windows
            </a>
          </nav>
        </div>
      )}
    </header>
  );
}
