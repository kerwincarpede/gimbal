import type { ReactNode } from "react";
import Dialog from "./Dialog";
import { Icon } from "./icons";
import { progressLabel, progressPercent, releaseDay, type UpdateInfo } from "./updates";
import type { Updates } from "./useUpdates";

function Changes({ info }: { info: UpdateInfo }) {
  const withItems = info.changes.filter((changes) => changes.items.length > 0);
  if (withItems.length === 0) {
    return <p className="upd-none">This update brings fixes and small improvements.</p>;
  }
  return (
    <div className="upd-changes">
      {withItems.map((changes) => (
        <section key={changes.version} aria-label={`Changes in ${changes.version}`}>
          <h3>
            <b className="mono">{changes.version}</b>
            {changes.version === info.version ? "What's new" : "Also included"}
          </h3>
          <ul>
            {changes.items.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>
      ))}
    </div>
  );
}

function Head({ title, lead, icon }: { title: string; lead: string; icon: ReactNode }) {
  return (
    <div className="upd-head">
      <span className="upd-icon" aria-hidden="true">{icon}</span>
      <div>
        <p className="upd-title">{title}</p>
        <p className="upd-lead">{lead}</p>
      </div>
    </div>
  );
}

/**
 * What the updater is doing, and the choices it needs from the user:
 * checking, up to date, an update with what it brings, its install's
 * progress, or why a check or install failed.
 */
export default function UpdateDialog({ updates }: { updates: Updates }) {
  const { version, available, state, error, installing, installError, closeDialog } = updates;
  const current = available?.info.current ?? version ?? "";
  let body: ReactNode;
  let footer: ReactNode = null;
  if (installing && available) {
    const percent = progressPercent(installing);
    body = (
      <>
        <Head icon={<Icon name="update" />} title={`Installing Gimbal ${available.info.version}`} lead="Gimbal restarts by itself when it's done." />
        <div
          className="upd-progress"
          role="progressbar"
          aria-label="Download"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={percent === null ? undefined : Math.round(percent)}
        >
          <i style={{ width: percent === null ? "35%" : `${percent}%` }} className={percent === null ? "unknown" : ""} />
        </div>
        <p className="upd-meta">
          <span>{progressLabel(installing.downloaded, installing.total)}</span>
          {percent !== null && <span>{Math.round(percent)}%</span>}
        </p>
      </>
    );
  } else if (installError && available) {
    body = (
      <>
        <Head icon={<Icon name="warn" />} title="Couldn't update Gimbal" lead={`Gimbal ${available.info.version} did not install. You still have ${current}.`} />
        <p className="msg bad" role="alert">{installError}</p>
      </>
    );
    footer = (
      <>
        <button type="button" className="btn" onClick={closeDialog}>Close</button>
        <button type="button" className="btn signal" data-autofocus onClick={() => void updates.install()}>Try again</button>
      </>
    );
  } else if (state === "checking") {
    body = (
      <div className="upd-head">
        <span className="spin" aria-hidden="true" />
        <div>
          <p className="upd-title">Checking for updates…</p>
          {current && <p className="upd-lead">You have {current}.</p>}
        </div>
      </div>
    );
    footer = <button type="button" className="btn" onClick={closeDialog}>Close</button>;
  } else if (state === "failed") {
    body = (
      <>
        <Head icon={<Icon name="warn" />} title="Couldn't check for updates" lead="Check your connection and try again." />
        {error && <p className="msg bad" role="alert">{error}</p>}
      </>
    );
    footer = (
      <>
        <button type="button" className="btn" onClick={closeDialog}>Close</button>
        <button type="button" className="btn signal" data-autofocus onClick={() => void updates.check()}>Try again</button>
      </>
    );
  } else if (available) {
    const day = releaseDay(available.info.date);
    body = (
      <>
        <Head
          icon={<Icon name="update" />}
          title={`Gimbal ${available.info.version} is available`}
          lead={`You have ${available.info.current}.${day ? ` Released ${day}.` : ""}`}
        />
        <Changes info={available.info} />
      </>
    );
    footer = (
      <>
        <span className="upd-note">Gimbal restarts to finish. Your leaders and workspaces stay as they are.</span>
        <button type="button" className="btn" onClick={closeDialog}>Later</button>
        <button type="button" className="btn signal" data-autofocus onClick={() => void updates.install()}>Install and restart</button>
      </>
    );
  } else {
    body = <Head icon={<Icon name="check" />} title="Gimbal is up to date" lead={`${current} is the newest version.`} />;
    footer = <button type="button" className="btn signal" data-autofocus onClick={closeDialog}>OK</button>;
  }
  return (
    <Dialog title="Updates" className="upd" top onClose={closeDialog} footer={footer}>
      <div className="dlg-body upd-body">{body}</div>
    </Dialog>
  );
}
