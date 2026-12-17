# Traceability graph of one safety function (FR-055, F-044; ADR-0039).
# Shared by the web app; terms as in web.ftl.

trace-link = Traceability graph
trace-link-label = Traceability graph of { $sf }
trace-title = Traceability graph { $sf }
trace-heading = Traceability graph: { $sf } { $name }
trace-back = Back to the analysis
trace-intro = Sensors and other value sources are on the left, program blocks in the middle, actuators on the right. Marked elements and connections lie on a path from a change to this safety function. LogicProof flags these paths as evidence for review; a qualified person decides.
trace-loading = Loading the traceability graph…
trace-view = View
trace-view-graph = Graph
trace-view-table = Table
trace-keys = Keys: Tab moves to the graph, arrow keys move between elements, Enter or Space shows an element's details, { $key } switches between graph and table.
trace-graph-label = Traceability graph of { $sf }: { $nodes ->
    [one] 1 element
   *[other] { $nodes } elements
  } and { $edges ->
    [one] 1 connection
   *[other] { $edges } connections
  }
trace-empty = This safety function has no graph: { $reason }
trace-column-input = Sensors and sources
trace-column-logic = Program blocks
trace-column-output = Actuators

trace-kind-sensor = Sensor or input
trace-kind-external-write = External write
trace-kind-start-values = Start values
trace-kind-clock = Clock
trace-kind-undefined-values = Undefined values
trace-kind-f-block = F-block
trace-kind-standard-block = Standard block
trace-kind-opaque-block = Protected block
trace-kind-unknown-code = Unknown code
trace-kind-collapsed = Collapsed chain
trace-kind-actuator = Actuator or output

trace-label-external-writes-unknown = External writes (writability unknown)
trace-label-start-values = Start values at restart
trace-label-clock = Clock and time
trace-label-undefined-values = Values never written
trace-label-unknown-code = Code not analysed
trace-collapsed-label = { $n ->
    [one] 1 element
   *[other] { $n } elements
  }

trace-impact-affected = Affected
trace-impact-unknown = Unknown
trace-impact-none = Not on a change path
trace-basis-change-path = A change reaches the function's outputs through it on a path that is not widened.
trace-basis-widened-change-path = Only a widened (over-approximated) path connects it to a change; the analysis cannot rule it out.
trace-basis-content-not-visible = The block's content is not visible (know-how protection); the analysis cannot rule it out.

trace-on-path = on the change path, step { $step }
trace-on-path-short = Step { $step }
trace-changed = changed
trace-unchanged-affected = unchanged · affected
trace-declared = in the safety-function register
trace-widened = widened
trace-version-old = old
trace-version-new = new
trace-versions = Versions
trace-call = call
trace-call-long = calls the block
trace-via-more = and { $n } more

trace-path-heading = Change path
trace-path-intro = The evidence path of the analysis, element by element ({ $version } version):
trace-path-none = The analysis reports no change path for this function.
trace-path-step-lines = { $n ->
    [one] 1 evidence line
   *[other] { $n } evidence lines
  }
trace-path-step-added = added: written by the last element
trace-unchanged-heading = Unchanged blocks on a change path
trace-unchanged-intro = These blocks were not edited but lie on a change path; they can need re-testing too.

trace-legend = Legend
trace-legend-sensor = Rounded: sensor or other input
trace-legend-block = Rectangle: standard block; double border with F: F-block
trace-legend-opaque = Hatched with lock: protected block or unknown code
trace-legend-source = Dashed: external write, start values, clock or undefined values
trace-legend-collapsed = Stacked: several unaffected blocks in a row, collapsed
trace-legend-actuator = Pointed: actuator or output
trace-legend-affected = Thick solid line and ▲: affected
trace-legend-unknown = Dashed line and ?: unknown
trace-legend-none = Thin line: not on a change path
trace-legend-step = Number in a circle: step of the change path
trace-legend-changed = Dotted outline and ~: changed element

trace-details = Element details
trace-details-none = Select an element to see its details.
trace-details-kind = Kind
trace-details-column = Column
trace-details-impact = Impact
trace-details-changes = Changes
trace-details-members = Contains
trace-details-detail = Engine detail
trace-details-in = Incoming connections
trace-details-out = Outgoing connections

trace-table-nodes = Elements of { $sf }
trace-table-edges = Connections of { $sf }
trace-col-step = Step
trace-col-element = Element
trace-col-kind = Kind
trace-col-column = Column
trace-col-impact = Impact
trace-col-notes = Notes
trace-col-from = From
trace-col-to = To
trace-col-how = How
trace-col-via = Via

trace-truncated = This graph is large: shown are { $shown } of { $total } elements and { $eshown } of { $etotal } connections.
trace-truncated-hidden = Elements not shown: { $affected } affected, { $unknown } unknown, { $none } not on a change path.
trace-truncated-hidden-edges = Connections not shown: { $affected } affected, { $unknown } unknown, { $none } not on a change path.
trace-truncated-kept = Always shown: every element on the change path or on a path through an unchanged block, every changed or affected element and every register signal, with the connections of the change path. Unknown elements are shown before elements that are not on a change path. The analysis result holds the whole graph ("Download the analysis result (JSON)" on the analysis page).

trace-hash-graph = Graph hash
trace-hash-impact = bound to the impact report
trace-notes = Notes from the analysis

error-trace-not-available = This analysis has no traceability graphs. Run the analysis again to compute them.
error-trace-function-not-found = This analysis has no traceability graph for this safety function.
