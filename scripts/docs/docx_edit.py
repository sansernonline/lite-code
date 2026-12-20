"""Edit and check the project's Word documents (docs/Lite-Code-*.docx).

The original generators that built these files are gone, so the .docx files
themselves are the source. This tool edits them in place and checks them.

Usage (from lite-code/):
    python scripts/docs/docx_edit.py dump    <docx>
    python scripts/docs/docx_edit.py ids     <docx> [<docx> ...]
    python scripts/docs/docx_edit.py replace <docx> <old> <new> [--write]

`replace` is a dry run unless --write is given. It keeps run formatting when
the old text sits inside one run; otherwise it rewrites the paragraph's text
into its first run (formatting of the later runs is lost, and it says so).
"""

import re
import sys

import docx
from docx.oxml.ns import qn

ID_PATTERN = re.compile(
    r"\b(FR-[A-Z]+-\d+|NFR-[A-Z]+-\d+|BR-[A-Z]*-?\d+|TC-[A-Z]+-\d+|CR-\d+)\b"
)
XML_SPACE = "{http://www.w3.org/XML/1998/namespace}space"


def paragraphs(doc):
    """Every paragraph element: body (tables included), headers and footers."""
    yield from doc.element.body.iter(qn("w:p"))
    for section in doc.sections:
        for part in (section.header, section.footer,
                     section.first_page_header, section.even_page_header):
            yield from part._element.iter(qn("w:p"))


def text_of(p_el):
    return "".join(t.text or "" for t in p_el.iter(qn("w:t")))


def replace_in(p_el, old, new):
    """Return (count, kept_format) for one paragraph."""
    full = text_of(p_el)
    if old not in full:
        return 0, True
    texts = list(p_el.iter(qn("w:t")))
    count = 0
    for t in texts:
        if t.text and old in t.text:
            count += t.text.count(old)
            t.text = t.text.replace(old, new)
            t.set(XML_SPACE, "preserve")
    if count:
        return count, True
    # old text spans several runs: put the whole paragraph into the first run
    texts[0].text = full.replace(old, new)
    texts[0].set(XML_SPACE, "preserve")
    for t in texts[1:]:
        t.text = ""
    return full.count(old), False


def cmd_dump(path):
    doc = docx.Document(path)
    for p in paragraphs(doc):
        line = text_of(p)
        if line.strip():
            print(line)


def cmd_ids(paths):
    for path in paths:
        found = ID_PATTERN.findall("\n".join(text_of(p) for p in paragraphs(docx.Document(path))))
        print(f"{path}: {len(found)} mentions · {len(set(found))} unique ids")


def cmd_replace(path, old, new, write):
    if not old:
        sys.exit("old text must not be empty")
    doc = docx.Document(path)
    total = merged = 0
    for p in paragraphs(doc):
        count, kept = replace_in(p, old, new)
        total += count
        merged += 0 if kept else 1
    print(f"{path}: {total} replaced · {merged} paragraphs lost run formatting")
    if total == 0:
        sys.exit(1)
    if write:
        doc.save(path)
    else:
        print("dry run — add --write to save")


def main(argv):
    if len(argv) < 2:
        sys.exit(__doc__)
    command, args = argv[0], argv[1:]
    if command == "dump" and len(args) == 1:
        cmd_dump(args[0])
    elif command == "ids":
        cmd_ids(args)
    elif command == "replace" and len(args) in (3, 4):
        cmd_replace(args[0], args[1], args[2], args[3:] == ["--write"])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
