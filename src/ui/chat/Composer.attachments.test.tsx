import { createRef } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { Composer } from "./Composer";
import { newComposer } from "./logic/composer";

const nothing = () => {};

describe("FR-CTX-09 the files in the message box", () => {
  it("FR-CTX-09_TC-CTX-037_an_image_the_model_cannot_see_is_a_chip_that_says_it_is_off", () => {
    const html = renderToStaticMarkup(
      <Composer
        composer={newComposer()}
        onComposer={nothing}
        draft=""
        onDraft={nothing}
        models={[{ id: "m", name: "llama3" }]}
        modelId="m"
        onModel={nothing}
        permId="ask"
        onPerm={nothing}
        notice=""
        onSend={nothing}
        inputRef={createRef()}
        files={[{ id: "a", name: "shot.png", offBecause: "llama3 ไม่รับภาพ" }]}
        onAttach={nothing}
      />,
    );

    expect(html).toContain("shot.png · ปิด (llama3 ไม่รับภาพ)");
    expect(html).toContain('aria-label="เอา shot.png ออก"');
    expect(html).toContain("แนบไฟล์");
  });
});
