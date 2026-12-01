import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import Dialog from "./Dialog";

function Opener({ onClose = () => {} }: { onClose?: () => void }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>Open</button>
      {open && (
        <Dialog
          title="Rename"
          eyebrow="Workspace"
          below={<p>Step one</p>}
          footer={<button type="button">Save</button>}
          className="set"
          top
          onClose={() => {
            onClose();
            setOpen(false);
          }}
        >
          <input aria-label="Name" />
        </Dialog>
      )}
    </>
  );
}

describe("Dialog", () => {
  it("shows its title, eyebrow, rows and footer, and focuses the first control", () => {
    render(<Opener />);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    const dialog = screen.getByRole("dialog", { name: "Rename" });
    expect(dialog).toHaveClass("dlg", "set");
    expect(dialog.parentElement).toHaveClass("dlg-layer", "top");
    expect(screen.getByText("Workspace")).toBeInTheDocument();
    expect(screen.getByText("Step one")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Close" })).toHaveFocus();
  });

  it("focuses an autofocus control first", () => {
    render(
      <Dialog title="Pick" onClose={() => {}}>
        <button type="button">First</button>
        <input aria-label="Search" data-autofocus />
      </Dialog>,
    );
    expect(screen.getByRole("textbox", { name: "Search" })).toHaveFocus();
    expect(screen.queryByRole("contentinfo")).not.toBeInTheDocument();
  });

  it("closes with Escape and gives focus back", () => {
    const onClose = vi.fn();
    render(<Opener onClose={onClose} />);
    const open = screen.getByRole("button", { name: "Open" });
    open.focus();
    fireEvent.click(open);
    fireEvent.keyDown(screen.getByRole("textbox", { name: "Name" }), { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(open).toHaveFocus();
  });

  it("closes with the close button and with a click outside", () => {
    const onClose = vi.fn();
    render(<Opener onClose={onClose} />);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    fireEvent.click(screen.getByTestId("scrim"));
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it("keeps Tab and Shift+Tab inside the dialog", () => {
    render(<Opener />);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    const close = screen.getByRole("button", { name: "Close" });
    const name = screen.getByRole("textbox", { name: "Name" });
    const save = screen.getByRole("button", { name: "Save" });

    save.focus();
    fireEvent.keyDown(save, { key: "Tab" });
    expect(close).toHaveFocus();

    fireEvent.keyDown(close, { key: "Tab", shiftKey: true });
    expect(save).toHaveFocus();

    // In the middle, Tab is left to the browser.
    name.focus();
    expect(fireEvent.keyDown(name, { key: "Tab" })).toBe(true);
    expect(fireEvent.keyDown(name, { key: "Tab", shiftKey: true })).toBe(true);
    expect(name).toHaveFocus();

    // Other keys do nothing.
    fireEvent.keyDown(name, { key: "a" });
    expect(name).toHaveFocus();
  });

  it("ignores Tab when nothing inside can take focus, and skips hidden controls", () => {
    const { rerender } = render(
      <Dialog title="Empty" onClose={() => {}}>
        <p>Nothing here</p>
      </Dialog>,
    );
    const close = screen.getByRole("button", { name: "Close" });
    close.setAttribute("disabled", "");
    expect(fireEvent.keyDown(screen.getByRole("dialog"), { key: "Tab" })).toBe(true);
    close.removeAttribute("disabled");

    rerender(
      <Dialog title="Empty" onClose={() => {}}>
        <button type="button">Visible</button>
        <div hidden>
          <button type="button">Hidden</button>
        </div>
      </Dialog>,
    );
    const visible = screen.getByRole("button", { name: "Visible" });
    visible.focus();
    fireEvent.keyDown(visible, { key: "Tab" });
    expect(screen.getByRole("button", { name: "Close" })).toHaveFocus();
  });
});
