import { describe, expect, it, vi } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { modelChoices } from "../../../core/chat/models";
import { runsHere } from "../../../core/providers/connections/test-helpers";
import { storedConnection } from "../../../core/providers/connections/stored";
import { appLog } from "../../app-log";
import { createChats } from "./chat-store";
import { threadView } from "./thread-view";

const connection = storedConnection(
  {
    id: "conn-1",
    name: "Ollama",
    dialect: "openai_compat",
    baseUrl: "http://localhost:11434/v1",
    presetId: "ollama",
    dataRoute: "on_device",
    status: "ready",
    hasSecret: false,
    secretHint: null,
  },
  [],
);
const route = modelChoices([connection], { "conn-1": runsHere("llama3") })[0].route;

function setup() {
  const fake = fakeCore();
  const chats = createChats(fake.core);
  const send = (text: string, isDirect?: boolean) => chats.send({ chatId: null, text, route, isDirect }, () => {});
  const order = () => fake.calls.map(([name]) => name).filter((n) => ["brain_run", "provider_request"].includes(n));
  const sent = () => (fake.named("provider_request")[0].request as { body: string }).body;
  const chatId = () => fake.conversations[0].id;
  const view = () => threadView(chats.store.get().threads[chatId()].rows, chats.store.get().threads[chatId()].live);
  return { fake, chats, send, order, sent, chatId, view };
}
const skipped = { state: "skipped", isNoticeDue: true, decision: { fallback: "schema_invalid" } };

describe("FR-BRAIN-02_the_step_before_each_turn", () => {
  it("asks Mini Brain about the stored turn before anything is sent", async () => {
    const { fake, send, order } = setup();

    await send("q");

    expect(order()).toEqual(["brain_run", "provider_request"]);
    expect(fake.named("brain_run")).toEqual([{ turnId: "turn-1", directSend: false }]);
  });

  it("FR-BRAIN-04_TC-BRAIN-005_sends_the_text_as_typed_when_the_step_is_skipped", async () => {
    const { fake, send, sent } = setup();
    fake.brain.outcome = skipped;

    await send("แก้บั๊กหน้าล็อกอิน");

    expect(JSON.parse(sent()).messages.at(-1).content).toBe("แก้บั๊กหน้าล็อกอิน");
  });

  it("FR-BRAIN-09_sends_when_the_step_itself_fails", async () => {
    const { fake, send } = setup();
    fake.fail.brain_run = "db_failed";

    await send("q");

    expect(fake.named("provider_request")).toHaveLength(1);
  });

  it("FR-BRAIN-07_TC-BRAIN-029_sends_a_raw_message_pressed_twice_once", async () => {
    const { fake, send } = setup();

    await Promise.all([send("ทดสอบ", true), send("ทดสอบ", true)]);

    expect(fake.named("turn_begin")).toHaveLength(1);
    expect(fake.named("provider_request")).toHaveLength(1);
    expect(fake.named("brain_run")).toEqual([{ turnId: "turn-1", directSend: true }]);
  });
});

describe("FR-EXEC-16_a_question_stopped_at_the_step_and_sent_again", () => {
  it("is given to the model once", async () => {
    const { fake, chats, send, sent, chatId } = setup();
    fake.brain.outcome = new Promise(() => {});
    const first = send("หนึ่ง");
    await vi.waitFor(() => expect(fake.named("brain_run")).toHaveLength(1));
    chats.stop(chatId(), Date.now() + 1000);
    await first;
    fake.brain.outcome = null;

    await chats.send({ chatId: chatId(), text: "หนึ่ง", route }, () => {});

    const { messages } = JSON.parse(sent()) as { messages: { content: string }[] };
    expect(messages.filter((m) => m.content === "หนึ่ง")).toHaveLength(1);
  });
});

describe("FR-BRAIN-09_the_step_never_holds_the_user", () => {
  it("TC-NFR-029_sends_each_of_10_turns_while_the_step_is_skipped", async () => {
    const { fake, send } = setup();
    fake.brain.outcome = skipped;

    for (let i = 0; i < 10; i++) await send(`q${i}`);

    expect(fake.named("provider_request")).toHaveLength(10);
  });

  it("stops at once while the step is still waiting, and closes the turn as stopped", async () => {
    const { fake, chats, send, chatId, view } = setup();
    fake.brain.outcome = new Promise(() => {});
    const sending = send("q");
    await vi.waitFor(() => expect(fake.named("brain_run")).toHaveLength(1));

    chats.stop(chatId(), Date.now() + 1000);
    await sending;

    expect(fake.named("brain_cancel")).toEqual([{ turnId: "turn-1" }]);
    expect(fake.named("provider_request")).toEqual([]);
    expect(fake.messages[chatId()].at(-1)).toMatchObject({ role: "assistant", status: "partial" });
    expect(view().at(-1)).toMatchObject({ status: "stopped" });
  });

  it("does not ask about a turn that goes on from a cut answer", async () => {
    const { fake, chats, send, chatId } = setup();
    fake.provider.isFinished = false;
    await send("q");
    fake.provider.isFinished = true;

    await chats.send({ chatId: chatId(), text: "", route, isResume: true }, () => {});

    expect(fake.named("provider_request")).toHaveLength(2);
    expect(fake.named("brain_run")).toHaveLength(1);
  });

  it("NFR-REL-05_the_reason_code_of_a_skipped_step_reaches_the_log", async () => {
    const { fake, send } = setup();
    const error = vi.spyOn(appLog, "error");
    fake.brain.outcome = { ...skipped, decision: { fallback: "timeout", reason: "timeout" } };

    await send("q");

    expect(error.mock.calls).toEqual([["mini brain skipped", { cause: "timeout" }]]);
    error.mockRestore();
  });

  it("FR-EXEC-16_a_stop_by_the_user_is_not_an_error_and_is_not_logged", async () => {
    const { fake, send } = setup();
    const error = vi.spyOn(appLog, "error");
    fake.brain.outcome = { ...skipped, decision: { fallback: "error", reason: "cancelled" } };

    await send("q");

    expect(error.mock.calls).toEqual([]);
    error.mockRestore();
  });
});

describe("FR-BRAIN-02_07_the_choices_of_the_message_box", () => {
  const ran = { state: "ran", isNoticeDue: false, isKeyUnreadable: false, decision: { intent: "question" } };
  const due = { state: "skipped", isNoticeDue: true, isKeyUnreadable: false, decision: { fallback: "error" } };

  it("FR-BRAIN-07_TC-BRAIN-009_raw_lasts_one_message", async () => {
    const { fake, chats, send } = setup();
    await chats.brain.choose(null, "raw");

    await send("หนึ่ง");
    await send("สอง");

    expect(fake.named("brain_run").map((a) => a.directSend)).toEqual([true, false]);
  });

  it("FR-BRAIN-02_TC-BRAIN-003_off_before_the_first_message_is_of_the_new_chat_only", async () => {
    const { fake, chats, send, chatId } = setup();
    await chats.brain.choose(null, "off");

    await send("q");
    await send("r");

    expect(fake.named("brain_thread_set")).toEqual([{ conversationId: chatId(), enabled: false }]);
    expect(fake.calls.map(([name]) => name).indexOf("brain_thread_set")).toBeLessThan(
      fake.calls.map(([name]) => name).indexOf("brain_run"),
    );
  });

  it("FR-BRAIN-09_TC-NFR-055_the_notice_stays_until_mini_brain_works_again", async () => {
    const { fake, chats, send } = setup();
    fake.brain.outcome = due;
    await send("q");
    fake.brain.outcome = { ...due, isNoticeDue: false };
    await send("r");
    expect(chats.brain.store.get().notice).toBe("down");

    fake.brain.outcome = ran;
    await send("s");

    expect(chats.brain.store.get().notice).toBeNull();
  });
});

describe("FR-BRAIN-02_the_screen_shows_a_choice_only_once_it_is_kept", () => {
  const config = { enabled: true, chatEnabled: null };
  const ran = { state: "ran", isNoticeDue: false, isKeyUnreadable: false, decision: { intent: "question" } };

  it("a_failed_off_for_all_leaves_it_on_and_says_so", async () => {
    const { fake, chats } = setup();
    chats.brain.store.set({ config: config as never });
    fake.brain.config = config;
    fake.fail.brain_config_set = "db_failed";

    await chats.brain.choose("chat-1", "allOff");

    expect(chats.brain.store.get().config?.enabled).toBe(true);
    expect(chats.brain.store.get().errors["chat-1"]).toContain("ลองเลือกอีกครั้ง");
  });

  it("a_failed_off_for_one_chat_leaves_it_on_and_says_so", async () => {
    const { fake, chats } = setup();
    fake.fail.brain_thread_set = "db_failed";

    await chats.brain.choose("chat-1", "off");

    expect(chats.brain.store.get().chats["chat-1"]).toBeUndefined();
    expect(chats.brain.store.get().errors["chat-1"]).toContain("ลองเลือกอีกครั้ง");
  });

  it("a_new_chat_whose_off_is_not_kept_says_so_and_this_message_still_skips_the_step", async () => {
    const { fake, chats, send, chatId } = setup();
    await chats.brain.choose(null, "off");
    fake.fail.brain_thread_set = "db_failed";

    await send("q");

    expect(chats.brain.store.get().chats[chatId()]).toBeUndefined();
    expect(chats.brain.store.get().errors[chatId()]).toContain("เลือก “ปิดแชตนี้” อีกครั้ง");
    expect(fake.named("brain_run")).toEqual([{ turnId: "turn-1", directSend: true }]);
  });

  it("the_error_leaves_with_the_next_choice_that_is_kept", async () => {
    const { fake, chats } = setup();
    fake.fail.brain_thread_set = "db_failed";
    await chats.brain.choose("chat-1", "off");
    delete fake.fail.brain_thread_set;

    await chats.brain.choose("chat-1", "off");

    expect(chats.brain.store.get()).toMatchObject({ errors: { "chat-1": "" }, chats: { "chat-1": false } });
  });

  it("FR-BRAIN-07_a_raw_message_does_not_show_the_result_of_the_one_before", async () => {
    const { fake, chats, send, chatId } = setup();
    fake.brain.outcome = ran;
    await send("หนึ่ง");
    const id = chatId();
    expect(chats.brain.store.get().last[id]).toBeDefined();

    fake.brain.outcome = { state: "off", isNoticeDue: false, isKeyUnreadable: false, decision: null };
    await chats.send({ chatId: id, text: "สอง", route }, () => {});

    expect(chats.brain.store.get().last[id]).toBeUndefined();
  });
});

describe("NFR-REL-05_the_notice_follows_the_rule_of_the_core", () => {
  const after = async (reason: string, isKeyUnreadable = false) => {
    const { fake, chats, send } = setup();
    chats.brain.store.set({ notice: "down" });
    fake.brain.outcome = { state: "skipped", isNoticeDue: false, isKeyUnreadable, decision: { reason } };
    await send("q");
    return chats.brain.store.get().notice;
  };

  it.each(["too_large", "bad_body", "off_schema", "abstain", "no_connection", "too_slow"])(
    "%s_ends_the_outage",
    async (reason) => {
      expect(await after(reason)).toBeNull();
    },
  );

  it.each(["cancelled", "not_local", "timeout", "no_model", "unreachable", "http_status"])(
    "%s_does_not_end_the_outage",
    async (reason) => {
      expect(await after(reason)).toBe("down");
    },
  );

  it("an_unreadable_key_does_not_end_the_outage", async () => {
    expect(await after("no_connection", true)).toBe("down");
  });
});

describe("FR-BRAIN-08_15f_a_computer_too_slow_for_mini_brain", () => {
  it("is not logged as an error at every message", async () => {
    const { fake, send } = setup();
    const error = vi.spyOn(appLog, "error");
    fake.brain.outcome = { state: "skipped", isNoticeDue: false, decision: { reason: "too_slow" } };

    await send("q");

    expect(error).not.toHaveBeenCalled();
    error.mockRestore();
  });

  it("ends what is being measured before an import", async () => {
    const { fake, chats } = setup();

    await chats.pause();

    expect(fake.named("brain_cancel")).toEqual([{}]);
  });
});

describe("FR-BRAIN-02_what_the_screen_holds_after_a_failure", () => {
  it("shows_what_the_core_kept_when_only_the_second_step_of_on_failed", async () => {
    const { fake, chats } = setup();
    chats.brain.store.set({ config: { enabled: false } as never, chats: { "chat-1": false } });
    fake.brain.config = { enabled: false, chatEnabled: null };
    fake.fail.brain_config_set = "db_failed";

    await chats.brain.choose("chat-1", "on");

    const { config, chats: switches, errors } = chats.brain.store.get();
    expect(fake.named("brain_config_get")).toEqual([{ conversationId: "chat-1" }]);
    expect([config?.enabled, switches["chat-1"]]).toEqual([false, null]);
    expect(errors["chat-1"]).toContain("ลองเลือกอีกครั้ง");
    expect(errors["chat-1"]).not.toContain("ค่าเดิม");
  });

  it("off_for_one_chat_keeps_the_notice_and_off_for_all_clears_it", async () => {
    const { chats } = setup();
    chats.brain.store.set({ notice: "down", config: { enabled: true } as never });

    await chats.brain.choose("chat-1", "off");
    expect(chats.brain.store.get().notice).toBe("down");
    await chats.brain.choose("chat-1", "allOff");

    expect(chats.brain.store.get().notice).toBeNull();
  });
});
