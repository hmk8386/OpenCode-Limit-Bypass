import { SiteFooter } from "./components/SiteFooter";
import { SiteHeader } from "./components/SiteHeader";
import { FinalCta } from "./sections/FinalCta";
import { Features } from "./sections/Features";
import { Hero } from "./sections/Hero";
import { HowItWorks } from "./sections/HowItWorks";
import { Install } from "./sections/Install";
import { Notes } from "./sections/Notes";
import { Overview } from "./sections/Overview";

export default function App() {
  return (
    <div id="top" className="page">
      <a className="skip-link" href="#main">
        Skip to content
      </a>
      <SiteHeader />
      <main id="main">
        <Hero />
        <Overview />
        <HowItWorks />
        <Features />
        <Install />
        <Notes />
        <FinalCta />
      </main>
      <SiteFooter />
    </div>
  );
}
