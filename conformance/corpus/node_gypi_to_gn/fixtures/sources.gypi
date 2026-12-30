# Comment lines are allowed here.
{
  'variables': {
    'use-doom%': 1,
    'title': 'Say "hi" for $5 in Köln',
  },
  'sources': [ '<(root)/b.cc', '<(root)/a.cc', '<(root)/a.cc' ],
  'defines': [ 'ENABLE_X', 'legacy' ],
  'nested': { 'flags': [ '-O2' ], 'empty': [] },
  'conditions': [ ['OS=="win"', { 'sources': [ 'win.cc' ] }] ],
}
