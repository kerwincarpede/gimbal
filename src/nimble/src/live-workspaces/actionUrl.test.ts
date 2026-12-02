import { describe, expect, it } from "vitest";
import { actionUrlProblem } from "./actionUrl";

describe("actionUrlProblem", () => {
  it("accepts web and email links", () => {
    for (const url of ["https://mail.example.com", " http://localhost:8080/inbox ", "HTTPS://Example.com", "mailto:team@example.com"]) {
      expect(actionUrlProblem(url)).toBeNull();
    }
  });

  it("refuses other schemes and incomplete links", () => {
    for (const url of ["file:///etc/passwd", "smb://server/share", "javascript:alert(1)", "https://", "https:///path", "mailto:", "mail.example.com", ""]) {
      expect(actionUrlProblem(url)).toBe("Enter an http://, https:// or mailto: URL.");
    }
  });
});
