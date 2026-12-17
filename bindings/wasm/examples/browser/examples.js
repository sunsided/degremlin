// Sample queries for the example picker. The first one loads on start.
export const EXAMPLES = [
  {
    name: "Type error",
    query: `// outE() gives edges, but out() needs vertices.
g.V().hasLabel('person').outE('knows').out('created').values('name')`,
  },
  {
    name: "Label typo",
    query: `// select() reads a label that no step defines.
g.V().as('person').out('knows').as('friend').
  select('preson', 'friend').by('name')`,
  },
  {
    name: "Recommendations",
    query: `// People who created what marko created, ranked.
g.V().has('person', 'name', 'marko').as('m').
  out('created').in('created').where(neq('m')).
  groupCount().by('name').
  order(local).by(values, desc)`,
  },
  {
    name: "Repeat",
    query: `// Friends and friends of friends, with their paths.
g.V().has('name', 'marko').
  repeat(out('knows').simplePath()).times(2).emit().
  path().by('name')`,
  },
  {
    name: "Several queries",
    query: `g.addV('person').property('name', 'Zoë').property('since', datetime('2024-01-01T00:00:00Z'))
g.V().hasId(1L, 2L).elementMap()
g.E().has('weight', gt(0.5d)).count()`,
  },
  {
    name: "Syntax error",
    query: `// A missing ) after 'marko'.
g.V().has('name', 'marko'.out()`,
  },
];
