import BarSettingsSection from "./BarSettingsSection";
import "../app/settings.css";
import "./bar-page.css";

/** Every Workspace bar setting, on its own page after Focus. macOS only. */
export default function BarPage() {
  return (
    <div className="bar-page set">
      <BarSettingsSection />
    </div>
  );
}
