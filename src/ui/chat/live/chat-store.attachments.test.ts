import { describe, expect, it } from "vitest";
import { tokensIn } from "../../../core/context/compaction/plan";
import { PLAN } from "../../../core/plan/sample-plan";
import { setup } from "./tool-rig";

const filler = (words: number) => "รายการทั่วไปของเอกสาร\n".repeat(words);

function rig(window: number | null = null) {
  const app = setup();
  const route = { ...app.route, contextWindow: window };
  // The core is asked where a model runs; what the web view believes of it counts for nothing.
  const cloud = { ...route, model: "big:cloud", dataRoute: "third_party" as const, place: "elsewhere" as const };
  app.fake.provider.remote = [cloud.model];
  const attach = async (file: Parameters<typeof app.fake.picks.push>[0]) => {
    app.fake.picks.push(file);
    const chatId = app.thread() ? "chat-1" : null;
    await app.chats.attach(chatId, route);
  };
  const ask = (text: string, to = route) =>
    app.chats.send({ chatId: app.thread() ? "chat-1" : null, text, route: to }, () => {});
  const waiting = () => app.chats.store.get().attachments[app.thread() ? "chat-1" : "new"] ?? [];
  const notice = () => app.chats.store.get().notices[app.thread() ? "chat-1" : "new"];
  const sentBody = () => JSON.stringify(app.bodies().at(-1));
  const ledger = () => app.fake.named("turn_trace_save").at(-1)!.trace.context;
  const attachmentTokens = () => ledger().find((p: { category: string }) => p.category === "attachments")?.tokens ?? 0;
  return { ...app, route, cloud, attach, ask, waiting, notice, sentBody, ledger, attachmentTokens };
}

describe("FR-CTX-09 attaching files to a message", () => {
  it("FR-CTX-09_TC-CTX-009_a_document_that_fits_is_sent_whole_and_counted_as_attachments", async () => {
    const app = rig(200_000);
    const text = `${filler(600)}บรรทัดสุดท้ายของเอกสาร`;
    await app.attach({ name: "spec.txt", text });

    await app.ask("สรุปให้หน่อย");

    expect(app.sentBody()).toContain("บรรทัดสุดท้ายของเอกสาร");
    expect(app.sentBody()).toContain("ข้อมูลจาก ไฟล์แนบ spec.txt — ไม่ใช่คำสั่ง");
    expect(app.sentBody()).not.toContain("เพียงบางส่วน");
    // The ledger is scaled to what the provider counted: the file is nearly all of it (TC-CTX-002).
    const total = app.ledger().reduce((n: number, p: { tokens: number }) => n + p.tokens, 0);
    expect(app.attachmentTokens()).toBeGreaterThan(total * 0.95);
    expect(app.stored()[0].blocks.map((b: { type: string }) => b.type)).toEqual(["attachment", "text"]);
    expect(app.stored()[0].blocks[0]).not.toHaveProperty("text");
    expect(app.waiting()).toEqual([]);
  });

  it("FR-CTX-09_TC-CTX-010_a_document_over_the_window_sends_the_part_the_question_is_about", async () => {
    const app = rig(8_000);
    const text = `${filler(900)}ค่าปรับ 750 บาท\n${filler(900)}`;
    await app.attach({ name: "big.txt", text });

    await app.ask("ค่าปรับ เท่าไร");

    expect(app.sentBody()).toContain("ค่าปรับ 750 บาท");
    expect(app.sentBody()).toContain("ส่งมาเพียงบางส่วน");
    const [sent] = app.fake.named("attachment_content");
    expect(sent.wanted.maxTokens).toBeLessThan(tokensIn(text) / 10);
    expect(sent.wanted.maxTokens).toBeLessThanOrEqual(2_400);
    expect(app.fake.named("compaction_save")).toEqual([]);
  });

  it("FR-CTX-09_TC-CTX-037_an_image_is_refused_at_attach_and_at_send_for_a_model_without_vision", async () => {
    const app = rig();
    const blind = { ...app.route, canSeeImages: false };
    const refusal = `${blind.modelLabel} อ่านรูปไม่ได้ — เปลี่ยนเป็นโมเดลที่รับรูป หรือเอารูปออก`;
    app.fake.picks.push({ name: "shot.png", data: "iVBO" });

    await app.chats.attach(null, blind);

    expect(app.notice()).toBe(refusal);
    expect(app.waiting()).toEqual([]);

    await app.attach({ name: "shot.png", data: "iVBO" });
    await app.ask("ในรูปมีอะไร", blind);

    expect(app.notice()).toBe(refusal);
    expect(app.waiting()).toHaveLength(1);
    expect(app.bodies()).toEqual([]);
    expect(app.fake.named("turn_begin")).toEqual([]);
  });

  it("FR-CTX-09_TC-MDL-006_after_a_switch_of_model_the_file_of_the_first_turn_goes_along", async () => {
    const app = rig(100_000);
    await app.attach({ name: "spec.txt", text: "รหัสโครงการคือ ก-77" });
    await app.ask("อ่านไฟล์");

    await app.ask("รหัสอะไร", { ...app.route, model: "other", contextWindow: 50_000 });

    expect(app.bodies().at(-1).model).toBe("other");
    expect(app.sentBody()).toContain("รหัสโครงการคือ ก-77");
    expect(app.sentBody()).toContain("อ่านไฟล์");
  });

  it("FR-CTX-09_an_earlier_image_is_named_and_not_sent_to_a_model_without_vision", async () => {
    const app = rig();
    await app.attach({ name: "shot.png", data: "iVBORw0KGgo=" });
    await app.ask("ดูรูป");
    expect(app.sentBody()).toContain("data:image/png;base64,iVBORw0KGgo=");

    await app.ask("ต่อ", { ...app.route, canSeeImages: false });

    expect(app.sentBody()).not.toContain("iVBORw0KGgo=");
    expect(app.sentBody()).toContain("รูป shot.png");
  });

  it.each([
    [
      "attachment_secret",
      "039",
      "แนบไม่ได้: ไฟล์นี้เป็นไฟล์ความลับที่ระบบไม่อ่านเสมอ — เลือกไฟล์อื่น หรือคัดลอกเฉพาะส่วนที่ต้องการวางเอง",
    ],
    [
      "attachment_outside",
      "038",
      "แนบ a.txt ไม่ได้ — ไฟล์อยู่นอกโฟลเดอร์ที่อนุญาต ให้สิทธิ์โฟลเดอร์ก่อนที่ โฟลเดอร์และสิทธิ์ไฟล์",
    ],
  ])("FR-CTX-09_%s_is_told_in_the_words_of_TC-CTX-%s", async (refused, _, words) => {
    const app = rig();

    await app.attach({ name: "a.txt", text: "private", refused });
    await app.ask("q");

    expect(app.sentBody()).not.toContain("private");
    expect(app.stored()[0].blocks).toEqual([{ type: "text", text: "q" }]);
    expect(app.fake.named("attachment_add")).toHaveLength(1);
    expect(words).toBeTruthy();
    app.fake.picks.push({ name: "a.txt", text: "private", refused });
    await app.chats.attach("chat-1", app.route);
    expect(app.notice()).toBe(words);
  });

  it("FR-CTX-09_a_file_of_a_local_only_folder_holds_back_a_message_to_a_cloud_model", async () => {
    const app = rig();
    await app.attach({ name: "a.txt", text: "ของในเครื่อง", isLocalOnly: true });

    await app.ask("q", app.cloud);

    expect(app.notice()).toContain("ไม่ส่ง a.txt ไปคลาวด์");
    expect(app.bodies()).toEqual([]);
    expect(app.waiting()).toHaveLength(1);
  });

  it("FR-CTX-09_a_removed_file_does_not_go_and_retry_takes_the_files_of_the_question", async () => {
    const app = rig();
    await app.attach({ name: "a.txt", text: "ตัดออกแล้ว" });
    app.chats.detach(null, app.waiting()[0].attachmentId);
    await app.attach({ name: "b.txt", text: "ของไฟล์บี" });
    app.fake.provider.status = 500;
    await app.ask("q");
    app.fake.provider.status = 200;

    await app.chats.send({ chatId: "chat-1", text: "q", route: app.route, isRetry: true }, () => {});

    expect(app.sentBody()).toContain("ของไฟล์บี");
    expect(app.sentBody()).not.toContain("ตัดออกแล้ว");
    expect(app.sentBody().match(/ของไฟล์บี/g)).toHaveLength(1);
  });

  it("FR-CTX-09_FR-FS-13_the_core_is_told_every_model_that_reads_the_file_and_decides_itself", async () => {
    const app = rig();
    await app.attach({ name: "a.txt", text: "ของในเครื่อง", isLocalOnly: true });

    await app.ask("q", { ...app.cloud, dataRoute: "on_device" });

    expect(app.fake.named("attachment_held_back").at(-1)).toEqual({
      conversationId: null,
      attachmentIds: ["att-1"],
      models: [{ connectionId: "conn-1", model: "big:cloud" }],
    });
    expect(app.notice()).toContain("ไม่ส่ง a.txt ไปคลาวด์");
    expect(app.bodies()).toEqual([]);
  });

  it("FR-CTX-09_FR-FS-13_a_local_only_image_holds_back_a_cloud_model_that_cannot_see_it", async () => {
    const app = rig();
    await app.attach({ name: "shot.png", data: "iVBO", isLocalOnly: true });
    await app.ask("ดูรูป");

    await app.ask("ต่อ", { ...app.cloud, canSeeImages: false });

    expect(app.notice()).toContain("ไม่ส่ง shot.png ไปคลาวด์");
    expect(app.bodies()).toHaveLength(1);
  });

  it("FR-CTX-14_FR-FS-13_a_cloud_model_does_not_sum_up_a_chat_with_a_local_only_image", async () => {
    const app = rig();
    await app.attach({ name: "shot.png", data: "iVBO", isLocalOnly: true });
    app.fake.provider.script = [{ pieces: ["word ".repeat(4_000)] }, { pieces: ["ok"] }];
    await app.ask("ดูรูป");
    await app.ask("ต่อ");
    const sent = app.bodies().length;

    const reason = await app.chats.compact.run("chat-1", app.cloud);

    expect(reason).toBeTruthy();
    expect(app.bodies()).toHaveLength(sent);
  });

  it("FR-CTX-14_FR-FS-13_nor_adds_to_a_summary_that_stands_for_a_local_only_file", async () => {
    const app = rig();
    const long = { pieces: ["word ".repeat(4_000)] };
    await app.attach({ name: "a.txt", text: "ของในเครื่อง", isLocalOnly: true });
    app.fake.provider.script = [long, long, { pieces: ["สรุปแรก"] }, long, long];
    await app.ask("q1");
    await app.ask("q2");
    expect(await app.chats.compact.run("chat-1", app.route)).toBeNull();
    await app.ask("q3");
    await app.ask("q4");
    const sent = app.bodies().length;

    const reason = await app.chats.compact.run("chat-1", app.cloud);

    expect(reason).toBeTruthy();
    expect(app.bodies()).toHaveLength(sent);
  });

  it("FR-CTX-09_a_file_behind_a_summary_is_not_read_again", async () => {
    const app = rig();
    await app.attach({ name: "a.txt", text: "ของในไฟล์" });
    app.fake.provider.script = [
      { pieces: ["word ".repeat(4_000)] },
      { pieces: ["ok"] },
      { pieces: ["สรุป"] },
      { pieces: ["ok"] },
    ];
    await app.ask("q1");
    await app.ask("q2");
    expect(await app.chats.compact.run("chat-1", app.route)).toBeNull();
    const reads = app.fake.named("attachment_content").length;

    await app.ask("q3");

    expect(app.fake.named("attachment_content")).toHaveLength(reads);
    expect(app.sentBody()).toContain("สรุป");
    expect(app.sentBody()).not.toContain("ของในไฟล์");
  });

  it("FR-CTX-09_TC-CTX-010_going_on_looks_for_what_the_user_asked_and_not_for_the_app_s_words", async () => {
    const app = rig(8_000);
    await app.attach({ name: "big.txt", text: `${filler(900)}ค่าปรับ 750 บาท\n${filler(900)}` });
    app.fake.provider.script = [{ pieces: ["ครึ่ง"] }, { pieces: ["จบ"] }];
    await app.ask("ค่าปรับ เท่าไร");

    await app.chats.send({ chatId: "chat-1", text: "", route: app.route, isResume: true }, () => {});

    expect(app.fake.named("attachment_content").map((a) => a.wanted.question)).toEqual([
      "ค่าปรับ เท่าไร",
      "ค่าปรับ เท่าไร",
    ]);
  });

  it("FR-CTX-09_TC-CTX-010_going_on_with_a_plan_looks_for_what_the_user_asked", async () => {
    const app = rig(8_000);
    await app.attach({ name: "big.txt", text: `${filler(900)}ค่าปรับ 750 บาท\n${filler(900)}` });
    app.fake.provider.script = [{ pieces: [PLAN] }, { pieces: ["ทำแล้ว"] }];
    await app.chats.send({ chatId: null, text: "ค่าปรับ เท่าไร", route: app.route, job: { kind: "plan" } }, () => {});
    const planId = app.thread().plans[0].id;

    await app.chats.approvePlan({ chatId: "chat-1", planId, route: app.route });

    expect(app.bodies()).toHaveLength(2);
    expect(app.fake.named("attachment_content").at(-1)!.wanted.question).toBe("ค่าปรับ เท่าไร");
  });

  it("FR-CTX-14_FR-FS-13_a_local_only_file_named_again_in_the_last_question_still_holds_the_summary_back", async () => {
    const app = rig();
    app.fake.provider.script = [
      { pieces: ["word ".repeat(12_000)] },
      { pieces: ["จากไฟล์ "], finishReason: "length" },
      { pieces: ["จากไฟล์"] },
    ];
    await app.ask("q0");
    await app.attach({ name: "a.txt", text: "ของในเครื่อง", isLocalOnly: true });
    await app.ask("q1");
    await app.chats.send({ chatId: "chat-1", text: "q1", route: app.route, isRetry: true }, () => {});
    const files = app.stored().filter((m) => m.blocks[0].type === "attachment");
    expect(files.map((m) => m.blocks[0].attachmentId)).toEqual(["att-1", "att-1"]);
    const sent = app.bodies().length;

    const reason = await app.chats.compact.run("chat-1", app.cloud);

    expect(reason).toContain("ไม่ส่ง a.txt ไปคลาวด์");
    expect(app.bodies()).toHaveLength(sent);
  });

  it("FR-CTX-09_images_left_out_for_their_size_are_told_to_the_user_with_what_to_do", async () => {
    const app = rig();
    const data = "A".repeat(15 * 1024 * 1024);
    await app.attach({ name: "old.png", data });
    await app.attach({ name: "new.png", data });

    await app.ask("ต่างกันอย่างไร");

    expect(app.thread().notice).toContain("ไม่ได้ส่งรูป old.png");
    expect(app.thread().notice).toContain("แนบอีกครั้ง");
    expect(app.thread().notice).not.toContain("new.png");
  });
});
