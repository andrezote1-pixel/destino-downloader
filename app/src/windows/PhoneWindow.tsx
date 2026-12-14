import { useEffect, useState } from "react";
import { WindowFrame } from "../components/WindowFrame";
import { Icon } from "../design/icons";
import { api } from "../lib/api";
import { t } from "../lib/i18n";
import type { PhoneLink } from "../lib/types";
import { toast } from "../lib/ui";
import { copyText, win } from "../lib/win";

/** Destino: the phone's page — send links from the iPhone and follow the downloads. */
export default function PhoneWindow() {
  const [link, setLink] = useState<PhoneLink | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tab, setTab] = useState<"page" | "share">("page");

  const load = (p: Promise<PhoneLink>) => {
    setError(null);
    p.then(setLink, (e) => setError(String(e)));
  };
  useEffect(() => load(api.phoneLink()), []);

  const copy = async (text: string) => {
    if (await copyText(text)) toast(t("Copied"), { kind: "success", ms: 1400 });
  };

  return (
    <WindowFrame kind="phone" title={t("Phone")} onClose={() => void win.close()} className="phone">
      <div className="phone__body">
        <div className="phone__tabs" role="tablist">
          <button type="button" role="tab" aria-selected={tab === "page"} className={tab === "page" ? "is-on" : ""} onClick={() => setTab("page")}>
            {t("Phone's page")}
          </button>
          <button type="button" role="tab" aria-selected={tab === "share"} className={tab === "share" ? "is-on" : ""} onClick={() => setTab("share")}>
            {t("“Share” button (Shortcut)")}
          </button>
        </div>

        {error ? (
          <div className="share__error">
            <Icon name="warning" size={18} className="text-warning" />
            <span>{error}</span>
            <button type="button" className="btn btn--sm" onClick={() => load(api.phoneLink())}>
              {t("Try again")}
            </button>
          </div>
        ) : tab === "page" ? (
          <div className="phone__page">
            {link ? <div className="share__qr" dangerouslySetInnerHTML={{ __html: link.qrSvg }} /> : <div className="share__qr share__qr--wait"><Icon name="retry" size={22} className="anim-spin" /></div>}
            <ol className="share__steps">
              <li>{t("Point the iPhone's camera at the code (same Wi-Fi as this computer) and open the page.")}</li>
              <li>{t("Paste any link there and tap Download: the computer starts at once. The list shows how the downloads are going.")}</li>
              <li>{t("To keep it on the iPhone: tap Share › Add to Home Screen. It becomes a Destino icon.")}</li>
            </ol>
          </div>
        ) : (
          <div className="phone__shortcut">
            <p className="phone__lead">{t("With a Shortcut, any app's Share button sends the link to the computer (Safari, YouTube, Instagram, Drive…) — at home or anywhere else. Make it once in the Shortcuts app:")}</p>
            <ol className="share__steps">
              <li>{t("Open Shortcuts › + › name it “Baixar no PC”. In its details, turn on “Show in Share Sheet” (receives URLs).")}</li>
              <li>{t("Add the action “URL Encode” with “Shortcut Input” (so links with # or & arrive whole).")}</li>
              <li>{t("Add the action “Get Contents of URL” and paste the address below, then add “URL Encoded Text” at its end.")}</li>
              <li>{t("Add “Show Notification” (optional). Done: in any app, Share › Baixar no PC.")}</li>
            </ol>
            <div className="phone__addr">
              <code className="ellipsis" title={link?.addUrl}>{link?.addUrl ?? "…"}</code>
              <button type="button" className="btn btn--sm" disabled={!link} onClick={() => link && void copy(link.addUrl)}>
                <Icon name="copy" size={14} /> {t("Copy")}
              </button>
            </div>
          </div>
        )}
        <p className="share__note">
          <Icon name="info" size={13} />{" "}
          {tab === "page"
            ? t("The page works on the home Wi-Fi (finished files have “Save on the iPhone”). If Windows asks, allow Destino Downloader on private networks.")
            : t("Away from home the link goes through ntfy.sh (a free notification service) in a secret channel that is only yours. Links sent while the computer is off start when it is on again (up to 12 hours).")}
        </p>
      </div>
      <footer className="dialog__footer">
        <button type="button" className="btn" disabled={!link} onClick={() => link && void copy(link.url)}>
          <Icon name="copy" size={15} /> {t("Copy page address")}
        </button>
        <button
          type="button"
          className="btn"
          onClick={() => {
            load(api.phoneNewAddress());
            toast(t("New address: the old page and Shortcut stopped working"), { ms: 2600 });
          }}
        >
          {t("New address")}
        </button>
        <span className="spacer" />
        <button
          type="button"
          className="btn"
          onClick={async () => {
            await api.phoneOff();
            void win.close();
          }}
        >
          {t("Turn off")}
        </button>
        <button type="button" className="btn btn--primary" autoFocus onClick={() => void win.close()}>
          {t("Done")}
        </button>
      </footer>
    </WindowFrame>
  );
}
