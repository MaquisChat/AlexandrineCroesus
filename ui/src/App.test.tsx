import { render, screen } from "@testing-library/react";
import { App } from "./App";
test("shows the app name and the empty-shell line", () => {
  render(<App />);
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Croesus");
  expect(screen.getByText("Empty shell.").tagName).toBe("P");
});
