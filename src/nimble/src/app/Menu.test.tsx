import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import Menu from "./Menu";

function example() {
  const select = vi.fn();
  render(
    <>
      <Menu label="More" items={[
        { label: "Rename", onSelect: select },
        { label: "Move up", disabled: true, onSelect: select },
        { label: "Remove…", danger: true, onSelect: select },
      ]} />
      <button type="button">Outside</button>
    </>,
  );
  return { trigger: screen.getByRole("button", { name: "More" }), select };
}

describe("Menu", () => {
  it("opens from the keyboard and moves focus through available choices", () => {
    const { trigger } = example();
    fireEvent.keyDown(trigger, { key: "ArrowDown" });
    const rename = screen.getByRole("menuitem", { name: "Rename" });
    const remove = screen.getByRole("menuitem", { name: "Remove…" });
    expect(rename).toHaveFocus();
    fireEvent.keyDown(rename, { key: "ArrowDown" });
    expect(remove).toHaveFocus();
    fireEvent.keyDown(remove, { key: "ArrowDown" });
    expect(rename).toHaveFocus();
    fireEvent.keyDown(rename, { key: "ArrowUp" });
    expect(remove).toHaveFocus();
    fireEvent.keyDown(remove, { key: "Home" });
    expect(rename).toHaveFocus();
    fireEvent.keyDown(rename, { key: "End" });
    expect(remove).toHaveFocus();
    fireEvent.keyDown(remove, { key: "Escape" });
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    expect(trigger).toHaveFocus();

    fireEvent.keyDown(trigger, { key: "ArrowUp" });
    const last = screen.getByRole("menuitem", { name: "Remove…" });
    expect(last).toHaveFocus();
    fireEvent.keyDown(last, { key: "Tab" });
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  });

  it("closes after a choice or a pointer press outside", () => {
    const { trigger, select } = example();
    fireEvent.click(trigger);
    fireEvent.click(screen.getByRole("menuitem", { name: "Remove…" }));
    expect(select).toHaveBeenCalledOnce();
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    expect(trigger).toHaveFocus();

    fireEvent.click(trigger);
    fireEvent.pointerDown(screen.getByRole("button", { name: "Outside" }));
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    expect(trigger).toHaveAttribute("aria-expanded", "false");
  });
});
