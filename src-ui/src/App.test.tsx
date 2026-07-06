import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import App from "./App";

describe("App", () => {
  it("renders skeleton text", () => {
    render(<App />);
    expect(screen.getByText("pdfreader skeleton")).toBeInTheDocument();
  });
});
