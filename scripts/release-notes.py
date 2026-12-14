"""Проверить разделы всех переводов и вывести английское описание выпуска."""
import re
import sys
import tomllib
from pathlib import Path


def section(text, version):
    headings = list(re.finditer(r'^## \[([^\]]+)\].*$', text, re.MULTILINE))
    indices = [i for i, heading in enumerate(headings) if heading[1] == version]
    if len(indices) != 1:
        raise ValueError(f'expected exactly one section [{version}]')
    i = indices[0]
    end = headings[i + 1].start() if i + 1 < len(headings) else len(text)
    body = text[headings[i].end():end].strip()
    if not re.search(r'^- \S', body, re.MULTILINE):
        raise ValueError(f'empty release notes [{version}]')
    return body


if __name__ == '__main__':
    version = tomllib.loads(Path('Cargo.toml').read_text(encoding='utf-8'))['package']['version']
    if sys.argv[1:] and sys.argv[1:] != ['v' + version]:
        sys.exit(f'expected tag v{version}')
    for name in ('CHANGELOG.ru.md', 'CHANGELOG.zh.md', 'CHANGELOG.md'):
        notes = section(Path(name).read_text(encoding='utf-8'), version)
    print(notes)
