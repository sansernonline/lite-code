import { describe, expect, it } from "vitest";
import { readPlan } from "./plan";
import { PLAN } from "./sample-plan";

const without = (heading: string) => PLAN.replace(`## ${heading}`, "");

describe("FR-EASE-04_TC-EASE-004_16e_a_plan_is_read_from_the_answer", () => {
  it("takes the title and the counts from the plan itself", () => {
    const plan = readPlan(PLAN);

    expect(plan).toMatchObject({ title: "ย้ายปุ่มบันทึก", goal: "ให้ปุ่มบันทึกอยู่บนสุด", fileCount: 2, stepCount: 3 });
    expect(plan?.sections.map((s) => s.heading)).toEqual([
      "เป้าหมาย",
      "ไฟล์ที่จะแก้",
      "ขั้นตอน",
      "วิธีตรวจว่าเสร็จ",
      "ความเสี่ยง",
    ]);
  });

  it.each(["เป้าหมาย", "ไฟล์ที่จะแก้", "ขั้นตอน", "วิธีตรวจว่าเสร็จ", "ความเสี่ยง"])(
    "is no plan without %s",
    (heading) => {
      expect(readPlan(without(heading))).toBeNull();
    },
  );

  it.each([
    ["words", "ตอบธรรมดา"],
    ["an empty part", PLAN.replace("เทสต์ผ่านทั้งหมด", "")],
    ["a part written twice", `${PLAN}\n## เป้าหมาย\nอีกอย่าง`],
    ["steps that are no list", PLAN.replace(/1\. [\s\S]*อีกครั้ง/, "ทำไปเรื่อย ๆ")],
    ["files it does not list", PLAN.replace(/- `src[\s\S]*ระยะห่าง/, "หลายไฟล์")],
    ["headings inside a code block", `\`\`\`text\n${PLAN}\`\`\``],
  ])("is no plan with %s", (_, answer) => {
    expect(readPlan(answer)).toBeNull();
  });

  it.each(["ไม่มี", "- ไม่มี"])("counts no file when it says %s", (none) => {
    expect(readPlan(PLAN.replace(/- `src[\s\S]*ระยะห่าง/, none))?.fileCount).toBe(0);
  });

  it("reads bold or numbered headings, and an answer wrapped as markdown", () => {
    const bold = PLAN.replace("## เป้าหมาย", "**1. เป้าหมาย:**").replace("## ความเสี่ยง", "### 5) ความเสี่ยง");

    expect(readPlan(bold)?.stepCount).toBe(3);
    expect(readPlan(`\`\`\`markdown\n${PLAN}\`\`\``)?.stepCount).toBe(3);
  });

  it("keeps the words before the first part, so nothing the user approves is hidden", () => {
    const plan = readPlan(PLAN.replace("## เป้าหมาย", "ขอเตือนก่อน\n\n## เป้าหมาย"));

    expect(plan?.intro).toEqual([{ kind: "text", text: "ขอเตือนก่อน" }]);
  });

  it("shows the words written on the lines that open and close a code block", () => {
    const fenced = "```text และลบโฟลเดอร์ X\nnpm test\n``` แล้วส่งขึ้นเซิร์ฟเวอร์";
    const plan = readPlan(PLAN.replace("เทสต์ผ่านทั้งหมด", fenced));

    expect(plan?.sections[3].blocks).toEqual([
      { kind: "code", text: "text และลบโฟลเดอร์ X\nnpm test\nแล้วส่งขึ้นเซิร์ฟเวอร์" },
    ]);
  });

  it("keeps the details of a step with the step", () => {
    const steps = readPlan(PLAN)?.sections[2].blocks;

    expect(steps).toEqual([
      { kind: "list", start: 1, indent: 0, items: ["เขียนเทสต์\n– ครอบของเดิม", "ย้ายปุ่ม", "ตรวจอีกครั้ง"] },
    ]);
  });

  it("numbers steps by the numbers, whatever is written between them", () => {
    const loose = PLAN.replace("2. ย้ายปุ่ม", "- หมายเหตุ\n\n2. ย้ายปุ่ม");

    expect(readPlan(loose)?.stepCount).toBe(3);
  });
});
