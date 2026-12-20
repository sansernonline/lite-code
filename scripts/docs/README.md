# เครื่องมือเอกสาร Word

เครื่องมือสำหรับแก้และตรวจไฟล์ `docs/Lite-Code-*.docx` ย้ายมาจาก `_to_delete/` เมื่อ 2026-12-20 เพื่อไม่ให้หายเมื่อล้างโฟลเดอร์ชั่วคราว

ตัวสร้างเอกสารชุดแรก (`_to_delete/build/*.py`) ถูกลบไปก่อนวันนั้นแล้ว ตอนนี้ตัวไฟล์ .docx คือต้นฉบับ ให้แก้ที่ไฟล์โดยตรงด้วยเครื่องมือนี้

| ไฟล์             | ใช้ทำอะไร                                                                                                                                          |
| ---------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| `docx_edit.py`   | `dump` ดูข้อความทั้งไฟล์ · `ids` นับรหัส FR/NFR/BR/TC/CR · `replace` แทนคำทุกที่ รวมตาราง หัวกระดาษ และท้ายกระดาษ (ไม่บันทึกจนกว่าจะใส่ `--write`) |
| `export_pdf.ps1` | ใช้ Word แปลงเป็น PDF เพื่อดูทุกหน้า เปิดไฟล์แบบอ่านอย่างเดียว                                                                                     |

ต้องมี Python กับ `python-docx` และต้องมี Microsoft Word สำหรับ export

```bash
cd lite-code
python scripts/docs/docx_edit.py ids ../docs/Lite-Code-SRS.docx
python scripts/docs/docx_edit.py replace ../docs/Lite-Code-SRS.docx "คำเดิม" "คำใหม่"          # ลองก่อน
python scripts/docs/docx_edit.py replace ../docs/Lite-Code-SRS.docx "คำเดิม" "คำใหม่" --write  # บันทึก
powershell -File scripts/docs/export_pdf.ps1 -OutDir ../_to_delete/<YYYY-MM-DD>-docs-check
```

ก่อนแก้ไฟล์ที่ส่งออกไปแล้ว ให้สำรองไว้ใน `_to_delete/` ก่อน และนับรหัสด้วย `ids` ทั้งก่อนและหลังแก้ ตัวเลขต้องเท่ากัน
