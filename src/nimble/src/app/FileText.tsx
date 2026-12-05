import { Fragment } from "react";

const FILE_NAME = /([\w.-]+\.(?:toml|json|zip))\b/g;

export default function FileText({ text }: { text: string }) {
  const parts = text.split(FILE_NAME);
  return (
    <>
      {parts.map((part, i) => (i % 2 === 1 ? <code key={i}>{part}</code> : <Fragment key={i}>{part}</Fragment>))}
    </>
  );
}
