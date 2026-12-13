import { useEffect, useState } from "react";
import { WindowFrame } from "../components/WindowFrame";
import { Icon } from "../design/icons";
import { api } from "../lib/api";
import { extensionOf } from "../lib/convert";
import { formatBytes } from "../lib/format";
import { t } from "../lib/i18n";
import { useApp } from "../lib/store";
import type { ShareLink } from "../lib/types";
import { toast } from "../lib/ui";
import { copyText, win } from "../lib/win";

/** Destino: a book (or PDF) for the iPad — a QR code the iPad's camera opens on the same Wi-Fi. */
export default function ShareWindow({ id }: { id: string }) {
  const item = useApp((s) => s.items[id]);
  const [link, setLink] = useState<ShareLink | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = () => {
    setError(null);
    api.shareBook(id).then(setLink, (e) => setError(String(e)));
  };
  useEffect(load, [id, item?.fileName]);

  const book = extensionOf(link?.fileName ?? item?.fileName ?? "") === "epub";

  return (
    <WindowFrame kind="share" title={t("Send to the iPad")} onClose={() => void win.close()} className="share">
      <div className="share__body">
        <h2 className="ellipsis" title={link?.fileName ?? item?.fileName}>
          {link?.fileName ?? item?.fileName ?? "…"}
        </h2>
        {link?.size ? <div className="share__size tnum">{formatBytes(link.size)}</div> : null}
        {error ? (
          <div className="share__error">
            <Icon name="warning" size={18} className="text-warning" />
            <span>{error}</span>
            <button type="button" className="btn btn--sm" onClick={load}>
              {t("Try again")}
            </button>
          </div>
        ) : link ? (
          // The SVG is made by the core (qrcode crate) from the link; it carries no script.
          <div className="share__qr" dangerouslySetInnerHTML={{ __html: link.qrSvg }} />
        ) : (
          <div className="share__qr share__qr--wait">
            <Icon name="retry" size={22} className="anim-spin" />
          </div>
        )}
        <ol className="share__steps">
          <li>{t("Open the iPad's camera and point it at the code (same Wi-Fi as this computer).")}</li>
          <li>{t("Tap the link that appears, then the blue button.")}</li>
          <li>{book ? t("Choose Open in Books: the book stays saved in the app.") : t("Tap Share and choose Books: the file stays saved in the app.")}</li>
        </ol>
        <p className="share__note">
          <Icon name="info" size={13} /> {t("If Windows asks, allow Destino Downloader on private networks — that's how the iPad reaches it.")}
        </p>
      </div>
      <footer className="dialog__footer">
        <button
          type="button"
          className="btn"
          disabled={!link}
          onClick={async () => {
            if (link && (await copyText(link.url))) toast(t("Link copied"), { kind: "success", ms: 1500 });
          }}
        >
          <Icon name="copy" size={15} /> {t("Copy link")}
        </button>
        <span className="spacer" />
        <button type="button" className="btn btn--primary" autoFocus onClick={() => void win.close()}>
          {t("Done")}
        </button>
      </footer>
    </WindowFrame>
  );
}
