import { StreamLanguage } from "@codemirror/language";
import FileText from "../app/FileText";
import { toml } from "@codemirror/legacy-modes/mode/toml";
import { linter, lintGutter } from "@codemirror/lint";
import { listen } from "@tauri-apps/api/event";
import { basicSetup, EditorView } from "codemirror";
import { useEffect, useRef, useState } from "react";
import Dialog from "../app/Dialog";
import { useToast } from "../app/toast";
import { CONFIG_CHANGED_EVENT, runtime } from "./api";
import { diagnostics } from "./textErrors";
import type { TextError } from "./types";
import "./codeEditor.css";

interface Props {
  /** The configuration file, such as `leaders` for leaders.toml. */
  file: string;
  onClose: () => void;
}

/**
 * Edits one configuration file as TOML: highlighted, checked by Rust as you
 * type, saved only once it has no problems, and offered for reloading when
 * the file changes outside Nimble.
 */
export default function CodeEditor({ file, onClose }: Props) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const toast = useToast();
  const [revision, setRevision] = useState<string | null>(null);
  const [errors, setErrors] = useState<TextError[]>([]);
  const [message, setMessage] = useState<string | null>(null);
  const [outside, setOutside] = useState(false);
  const [saving, setSaving] = useState(false);

  const load = () =>
    runtime({ kind: "readFile", file }).then(({ text, revision: rev }) => {
      setRevision(rev);
      setOutside(false);
      setMessage(null);
      const current = view.current;
      if (current) current.dispatch({ changes: { from: 0, to: current.state.doc.length, insert: text } });
    });

  useEffect(() => {
    if (!host.current) return;
    const check = linter(async (editor) => {
      const found = await runtime({ kind: "checkFile", file, text: editor.state.doc.toString() });
      setErrors(found);
      return diagnostics(editor.state.doc, found);
    }, { delay: 300 });
    view.current = new EditorView({
      parent: host.current,
      extensions: [basicSetup, StreamLanguage.define(toml), check, lintGutter(), EditorView.lineWrapping],
    });
    load().catch((e: unknown) => setMessage(String(e)));
    return () => {
      view.current?.destroy();
      view.current = null;
    };
    // The file is fixed for the dialog's life.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [file]);

  useEffect(() => {
    let stop: (() => void) | undefined;
    let gone = false;
    listen<{ revision: string; file?: string }>(CONFIG_CHANGED_EVENT, (event) => {
      if (!event.payload.file || event.payload.file === file) setOutside(true);
    })
      .then((unlisten) => (gone ? unlisten() : (stop = unlisten)))
      .catch(() => undefined);
    return () => {
      gone = true;
      stop?.();
    };
  }, [file]);

  const save = async () => {
    const current = view.current;
    if (!current || revision === null) return;
    setSaving(true);
    try {
      const result = await runtime({ kind: "saveFile", file, text: current.state.doc.toString(), basedOn: revision });
      if (result.saved) {
        toast(`${file}.toml saved`);
        onClose();
      } else {
        setErrors(result.errors);
      }
    } catch (e) {
      setMessage(String(e));
      // A save the file moved past: offer its new text.
      if (String(e).includes("changed outside Nimble")) setOutside(true);
    } finally {
      setSaving(false);
    }
  };

  const blocked = errors.length > 0;
  return (
    <Dialog
      title={`${file}.toml`}
      eyebrow="Edit as code"
      className="code-dlg"
      onClose={onClose}
      scrimCloses={false}
      footer={
        <>
          {outside && (
            <button type="button" className="btn sm" onClick={() => load().catch((e: unknown) => setMessage(String(e)))}>
              Reload
            </button>
          )}
          <button type="button" className="btn sm" onClick={onClose}>Cancel</button>
          <button type="button" className="btn signal sm" disabled={blocked || saving || revision === null} onClick={() => void save()}>
            Save
          </button>
        </>
      }
    >
      <div className="code-body">
        {outside && <p className="msg warn">This file changed outside Nimble. Reload it before saving.</p>}
        {blocked && (
          <p className="msg bad" role="alert">
            Fix {errors.length === 1 ? "this problem" : "these problems"} to save: <FileText text={errors.map((e) => `line ${e.line}, column ${e.column}: ${e.message}`).join("; ")} />
          </p>
        )}
        {message && <p className="msg bad" role="alert"><FileText text={message} /></p>}
        <div ref={host} className="code-host" data-testid="code-editor" />
      </div>
    </Dialog>
  );
}
