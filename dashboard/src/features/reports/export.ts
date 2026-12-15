export type Cell = string | number | boolean | null;
export type Row = Record<string, Cell>;
export function csvCell(value: Cell | undefined) {
  let text = String(value ?? '');
  if (typeof value === 'string' && /^(?:[\t\r\n]|\s*[=+@-])/.test(text)) text = "'" + text;
  return '"' + text.replaceAll('"', '""') + '"';
}
export function csv(rows: Row[]) {
  const columns = Object.keys(rows[0] || {});
  return [
    columns.map(csvCell).join(','),
    ...rows.map((r) => columns.map((c) => csvCell(r[c])).join(','))
  ].join('\r\n');
}
export function download(filename: string, type: string, text: string) {
  const url = URL.createObjectURL(new Blob([text], { type }));
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
export interface Report {
  organization: string;
  category: string;
  generatedAt: string;
  source: string;
  filters: Record<string, string | number>;
  rows: Row[];
  partial: boolean;
}
export function exportReport(report: Report, format: 'csv' | 'json') {
  const name =
    'ecoscan-' +
    report.category +
    (report.partial ? '-partial' : '') +
    '-' +
    report.generatedAt.slice(0, 10);
  if (format === 'csv')
    download(
      name + '.csv',
      'text/csv;charset=utf-8',
      csv(
        report.rows.map((r) => ({
          organization: report.organization,
          source: report.source,
          generatedAt: report.generatedAt,
          partial: report.partial,
          ...r
        }))
      )
    );
  else download(name + '.json', 'application/json', JSON.stringify(report, null, 2));
}
