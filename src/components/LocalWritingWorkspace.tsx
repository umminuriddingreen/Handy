import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { requestAccessibilityPermission } from "tauri-plugin-macos-permissions-api";

type Status = { enabled: boolean; accessibility: boolean; corrections: number };
type Issue = {
  start: number;
  end: number;
  original: string;
  message: string;
  suggestions: string[];
};

export default function LocalWritingWorkspace() {
  const { t } = useTranslation();
  const [status, setStatus] = useState<Status>();
  const [text, setText] = useState(
    () => localStorage.getItem("handy-local-draft") ?? "",
  );
  const [issues, setIssues] = useState<Issue[]>([]);
  const [voices, setVoices] = useState<string[]>([]);
  const [voice, setVoice] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [checked, setChecked] = useState(false);
  const revision = useRef(0);
  useEffect(() => {
    localStorage.setItem("handy-local-draft", text);
  }, [text]);
  const run = async (action: () => Promise<unknown>) => {
    setError("");
    try {
      await action();
    } catch (e) {
      setError(String(e));
    }
  };
  useEffect(() => {
    const refresh = () =>
      invoke<Status>("writing_status")
        .then(setStatus)
        .catch((e) => setError(String(e)));
    void refresh();
    void invoke<string[]>("speech_voices")
      .then(setVoices)
      .catch((e) => setError(String(e)));
    const timer = window.setInterval(refresh, 1500);
    return () => window.clearInterval(timer);
  }, []);
  useEffect(() => {
    if (!status?.accessibility) return;
    void Promise.all([
      invoke("initialize_enigo"),
      invoke("initialize_shortcuts"),
    ]).catch((e) => setError(String(e)));
  }, [status?.accessibility]);
  const button =
    "rounded-lg border border-mid-gray/30 px-4 py-2 hover:bg-mid-gray/15 disabled:opacity-40";
  return (
    <main className="mx-auto max-w-3xl p-8 space-y-6 overflow-y-auto h-screen">
      <header className="space-y-2">
        <h1 className="text-3xl font-semibold">{t("writing.title")}</h1>
        <p className="opacity-70">{t("writing.subtitle")}</p>
        <a className="underline" href="/?dictation">
          {t("writing.dictation")}
        </a>
      </header>
      <section className="rounded-xl border border-mid-gray/25 p-5 space-y-3">
        <h2 className="text-lg font-semibold">{t("writing.auto")}</h2>
        <p>
          {t(status?.accessibility ? "writing.ready" : "writing.permission")}
        </p>
        <div className="flex flex-wrap gap-3">
          <button
            className={button}
            disabled={!status}
            onClick={() =>
              run(async () => {
                await invoke("set_autocorrect", { enabled: !status?.enabled });
                setStatus(await invoke<Status>("writing_status"));
              })
            }
          >
            {t(status?.enabled ? "writing.pause" : "writing.resume")}
          </button>
          {!status?.accessibility && (
            <button
              className={button}
              onClick={() =>
                run(async () => {
                  await requestAccessibilityPermission();
                  await invoke("open_writing_accessibility");
                })
              }
            >
              {t("writing.settings")}
            </button>
          )}
        </div>
        <p className="text-sm opacity-70">{t("writing.shortcuts")}</p>
        <p className="text-sm opacity-70">
          {t("writing.count", { count: status?.corrections ?? 0 })}
        </p>
      </section>
      <section className="space-y-3">
        <h2 className="text-lg font-semibold">{t("writing.editor")}</h2>
        <textarea
          aria-label={t("writing.editor")}
          className="w-full min-h-44 rounded-xl border border-mid-gray/30 bg-transparent p-4"
          value={text}
          onChange={(e) => {
            revision.current++;
            setText(e.target.value);
            setIssues([]);
            setChecked(false);
          }}
          placeholder={t("writing.placeholder")}
        />
        <div className="flex flex-wrap gap-3">
          <button
            className={button}
            disabled={!text.trim() || busy}
            onClick={() =>
              run(async () => {
                setBusy(true);
                const at = revision.current;
                try {
                  const result = await invoke<Issue[]>("check_writing", {
                    text,
                  });
                  if (at === revision.current) {
                    setIssues(result);
                    setChecked(true);
                  }
                } finally {
                  setBusy(false);
                }
              })
            }
          >
            {t(busy ? "writing.checking" : "writing.check")}
          </button>
          <select
            aria-label={t("writing.voice")}
            className={button}
            value={voice}
            onChange={(e) => setVoice(e.target.value)}
          >
            <option value="">{t("writing.voice")}</option>
            {voices.map((v) => (
              <option key={v} value={v}>
                {v}
              </option>
            ))}
          </select>
          <button
            className={button}
            disabled={!text.trim()}
            onClick={() =>
              run(() => invoke("speak_text", { text, voice: voice || null }))
            }
          >
            {t("writing.read")}
          </button>
          <button
            className={button}
            onClick={() => run(() => invoke("stop_speaking"))}
          >
            {t("writing.stop")}
          </button>
        </div>
        {checked && issues.length === 0 && <p>{t("writing.noIssues")}</p>}
        {issues.map((issue, index) => (
          <article
            key={`${issue.start}-${index}`}
            className="border border-mid-gray/25 rounded-lg p-4 space-y-2"
          >
            <p>{issue.message}</p>
            <p className="text-sm opacity-70">{issue.original}</p>
            {issue.suggestions.map((replacement, i) => (
              <button
                key={i}
                className={button}
                onClick={() => {
                  if (text.slice(issue.start, issue.end) !== issue.original)
                    return;
                  setText(
                    text.slice(0, issue.start) +
                      replacement +
                      text.slice(issue.end),
                  );
                  setIssues([]);
                  setChecked(false);
                }}
              >
                {replacement || t("writing.remove")}
              </button>
            ))}
          </article>
        ))}
      </section>
      {error && (
        <p role="alert" className="text-red-500">
          {error}
        </p>
      )}
    </main>
  );
}
