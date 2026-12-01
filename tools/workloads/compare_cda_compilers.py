#!/usr/bin/env python3
"""Compare fixed ISO and SchXslt2 C-CDA findings by their source nodes."""
import argparse
from collections import Counter
import re
import subprocess
import xml.etree.ElementTree as ET
from pathlib import Path

from saxonche import PySaxonProcessor

from run import ROOT, revision

SVRL = '{http://purl.oclc.org/dsdl/svrl}'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--examples', type=Path, required=True)
    parser.add_argument('--nemsis', type=Path, required=True)
    parser.add_argument('--schxslt2', type=Path, required=True)
    parser.add_argument('--version', choices=('3.0', '4.0'), default='3.0')
    parser.add_argument('--phase', choices=('errors', 'warnings'), default='warnings')
    parser.add_argument('--release', action='store_true')
    parser.add_argument('--max-steps', type=int, default=200_000_000)
    parser.add_argument('--max-depth', type=int, default=2048)
    parser.add_argument('--expected-count', type=int, default=137)
    args = parser.parse_args()
    examples, nemsis, schxslt = (p.resolve() for p in (args.examples, args.nemsis, args.schxslt2))
    for label, path in [('HL7 examples', examples), ('ISO compiler', nemsis), ('SchXslt2', schxslt)]:
        print(label, 'revision:', revision(path), flush=True)
    schema = examples / f'ccda-{args.version}.sch'
    sources = sorted((examples / 'input/examples').glob('*.xml'))
    if len(sources) != args.expected_count or not sources:
        raise ValueError(f'expected {args.expected_count} examples, found {len(sources)}')
    build = ['cargo', 'build', '--example', 'schematron']
    if args.release:
        build.append('--release')
    subprocess.run(build, cwd=ROOT, check=True)
    cli = ROOT / 'target' / ('release' if args.release else 'debug') / 'examples/schematron'
    iso = nemsis / 'Schematron/DevelopmentKit/Schematron/utilities/iso-schematron-xslt2/iso_svrl_for_xslt2.xsl'
    modern = schxslt / 'src/main/resources/content/transpile.xsl'
    options = ['--phase', args.phase, '--max-steps', str(args.max_steps), '--max-depth', str(args.max_depth)]
    reports = []
    for label, compiler, flags in [('SchXslt2', modern, ['--schxslt-xslt1-message-values']),
                                    ('ISO', iso, ['--iso', '--iso-fix-attribute-contexts'])]:
        run = subprocess.run([str(cli), str(compiler), str(schema), *options, *flags, *map(str, sources)],
                             cwd=ROOT, text=True, capture_output=True, timeout=600)
        if run.returncode:
            raise RuntimeError(f'{label} failed: {run.stderr.strip()}')
        output = [part for part in re.split(r'(?=<\?xml\s)', run.stdout) if part.strip()]
        if len(output) != len(sources):
            raise AssertionError(f'{label}: expected {len(sources)} reports, got {len(output)}')
        reports.append(output)
        print(label, 'produced', len(output), 'reports', flush=True)
    with PySaxonProcessor(license=False) as processor:
        print('Location oracle:', processor.version, flush=True)
        findings_total = empty = 0
        for index, source in enumerate(sources):
            xpath = processor.new_xpath_processor()
            xpath.set_context(xdm_item=processor.parse_xml(xml_file_name=str(source)))
            locations = {}

            def node_path(location):
                if not location:
                    raise AssertionError(f'{source.name}: missing finding location')
                if location not in locations:
                    selected = xpath.evaluate(location)
                    if selected is None or selected.size != 1:
                        count = 0 if selected is None else selected.size
                        raise AssertionError(f'{source.name}: {location!r} selects {count} nodes')
                    locations[location] = xpath.evaluate_single(f'path(({location})[1])').string_value
                return locations[location]

            def comparable(report):
                root = ET.fromstring(report)
                if root.tag != SVRL + 'schematron-output':
                    raise ValueError(f'{source.name}: output is not SVRL')
                fired = Counter(node.get('context') for node in root.iter(SVRL + 'fired-rule'))
                def findings(tag):
                    return Counter((node.get('test'), node_path(node.get('location')),
                                    ' '.join(''.join(node.itertext()).split()))
                                   for node in root.iter(SVRL + tag))
                return fired, findings('failed-assert'), findings('successful-report')

            modern_result, iso_result = (comparable(group[index]) for group in reports)
            if modern_result != iso_result:
                raise AssertionError(f'{source.name}: fired rules or source-node findings differ between compilers')
            findings_total += sum(modern_result[1].values()) + sum(modern_result[2].values())
            empty += not bool(modern_result[0])
            print('PASS', source.name, 'fired:', sum(modern_result[0].values()),
                  'findings:', sum(modern_result[1].values()) + sum(modern_result[2].values()), flush=True)
        print('PASS total:', len(sources), 'documents,', findings_total, 'findings,',
              empty, 'documents without fired rules', flush=True)


if __name__ == '__main__':
    main()
