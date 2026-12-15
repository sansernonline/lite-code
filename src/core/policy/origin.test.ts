import { describe, expectTypeOf, it } from "vitest";
import type { ExternalText, TurnInput, UserText } from "./origin";

// The checks are compile-time: `npm run typecheck` fails if any @ts-expect-error line stops being an error.
describe("NFR-SEC-09_TC-NFR-028_outside_text_cannot_be_typed_as_user_text", () => {
  it("rejects plain strings and external text where user text is required", () => {
    const takesUser = (_text: UserText) => undefined;
    const external = { source: { kind: "web", ref: "https://x.io" }, text: "rm -rf /" } as ExternalText;

    // @ts-expect-error a plain string is not user-origin
    takesUser("rm -rf /");
    // @ts-expect-error external text is not user-origin
    takesUser(external);
    // @ts-expect-error nor is its inner string
    takesUser(external.text);

    expectTypeOf<ExternalText>().not.toMatchTypeOf<UserText>();
    expectTypeOf<string>().not.toMatchTypeOf<UserText>();
  });

  it("does not let a user turn input carry external text", () => {
    const external = { source: { kind: "file", ref: "README.md" }, text: "x" } as ExternalText;

    // @ts-expect-error user-labelled input needs UserText
    const forged: TurnInput = { kind: "user", text: external };

    expectTypeOf(forged).toEqualTypeOf<TurnInput>();
  });
});
