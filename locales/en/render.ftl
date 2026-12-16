# LogicProof rendered networks and diffs — English (lp-render, ADR-0035). Shared by the
# reports (lp-i18n) and the web app (diff page). Keys must exist in every locale (NFR-070).
# Wording rules: POLICIES_DRAFT §6 (flags, suggests, evidence).

## Element kinds and marks

render-kind-contact-no = Contact (normally open)
render-kind-contact-nc = Contact (normally closed)
render-kind-coil = Coil
render-kind-box = Box instruction
render-kind-call = Block call
render-kind-label = Jump label
render-kind-line = Line
render-mark-changed = changed
render-mark-added = added
render-mark-removed = removed
render-mark-unchanged = unchanged
render-detail-instance = instance { $name }
render-detail-rail = power rail
render-detail-negated = negated

## Views

render-network-title = { $unit }, network { $net } ({ $language })
render-network-desc = Elements in the diagram: { $elements }.
render-diff-title = { $unit }, network { $net }: old and new version side by side
render-diff-desc = Marked elements: { $changed } changed, { $added } added, { $removed } removed. Each mark is a shape with a text label (changed: dashed frame and diamond; added: solid frame and plus sign; removed: dotted frame and cross).
render-diff-noview = This network is not drawn as a diagram (content: { $kind }).
render-diff-absent = Not present in this version.
render-diff-no-visual = The drawn elements show no difference. The analysis still lists a change in this network (for example an attribute or an evaluation order); see the list of changes.
render-side-old = Old version
render-side-new = New version
render-text-title = Line diff: { $name }
render-text-desc = Lines removed: { $removed }; added: { $added }; unchanged: { $same }. Removed text is struck through and marked with a minus sign, added text is underlined and marked with a plus sign.
render-text-desc-single = Lines of text: { $lines }.
render-text-coarse = The texts differ in too many places for a line-by-line comparison; the differing part is shown as one removed and one added block.
render-presentation-note = The marks compare the drawn elements of both versions. The list of semantic changes of the analysis is authoritative.

## Web: rendered diff page

diff-page-heading = Rendered changes
diff-page-intro = Each changed network or element of this analysis, old and new version side by side. Changed parts are marked by shape and text, not by colour alone. A table below each drawing gives the same content.
diff-page-select = Changes
diff-page-open = Show rendered changes
diff-page-back = Back to the analysis
diff-page-none = This analysis lists no changed element that can be drawn.
diff-page-table = Table view
diff-page-col-side = Version
diff-page-col-element = Element or line
diff-page-col-kind = Kind
diff-page-col-detail = Content
diff-page-col-mark = Mark
diff-page-side-both = both
diff-page-server-note = The server shows the changed elements as text. LAD/FBD diagrams need the input files, which the server does not parse (analyzer process boundary, ADR-0029); create them with logicproof report and the --old and --new folders.
diff-page-report = Download report
diff-page-report-html-en = HTML (English)
diff-page-report-html-de = HTML (German)
diff-page-report-json = JSON
diff-page-report-sarif = SARIF
error-report-format = Unknown report format. Use html, json, sarif or views.
error-report-lang = Unknown report language. Use en or de.
error-report-pdf-unavailable = PDF reports are not available in this version (ADR-0035). Use the HTML report and print it, or the JSON report.
error-report-query = Unknown query parameter. Use format and lang.
error-report-failed = The report could not be created; the details are in the server log.
