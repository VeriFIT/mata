/*
 @licstart  The following is the entire license notice for the JavaScript code in this file.

 The MIT License (MIT)

 Copyright (C) 1997-2020 by Dimitri van Heesch

 Permission is hereby granted, free of charge, to any person obtaining a copy of this software
 and associated documentation files (the "Software"), to deal in the Software without restriction,
 including without limitation the rights to use, copy, modify, merge, publish, distribute,
 sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
 furnished to do so, subject to the following conditions:

 The above copyright notice and this permission notice shall be included in all copies or
 substantial portions of the Software.

 THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
 BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
 NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
 DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

 @licend  The above is the entire license notice for the JavaScript code in this file
*/
var NAVTREE =
[
  [ "Mata", "index.html", [
    [ "Mata: The Automata Library", "index.html", "index" ],
    [ "Nondeterministic Finite Automata (NFAs)", "nfa.html", [
      [ "The design of NFAs in Mata", "nfa.html#nfa_design", null ],
      [ "Working with NFAs", "nfa.html#nfa_usage", null ]
    ] ],
    [ "Nondeterministic Finite Transducers (NFTs)", "nft.html", [
      [ "The design of NFTs in Mata", "nft.html#nft_design", null ],
      [ "Working with NFTs", "nft.html#nft_usage", null ],
      [ "Representing words in NFTs", "nft.html#nft_word", null ]
    ] ],
    [ "Synchronized Iterator", "synchronized_iterator.html", null ],
    [ "Contributing guidelines", "contributing.html", [
      [ "Getting started", "contributing.html#getting-started", null ],
      [ "Getting Help", "contributing.html#getting-help", null ],
      [ "Bug Fixes", "contributing.html#bug-fixes", null ],
      [ "New Features", "contributing.html#new-features", null ],
      [ "Pull Request Process", "contributing.html#pull-request-process", [
        [ "Commit messages", "contributing.html#commit-messages", null ],
        [ "Referencing issues", "contributing.html#referencing-issues", null ]
      ] ],
      [ "Code and design style", "contributing.html#code-and-design-style", [
        [ "Code Formatting", "contributing.html#code-formatting", [
          [ "With Nix", "contributing.html#with-nix", null ],
          [ "Without Nix", "contributing.html#without-nix", null ]
        ] ],
        [ "Naming Conventions", "contributing.html#naming-conventions", null ],
        [ "TODO and similar message format", "contributing.html#todo-and-similar-message-format", null ],
        [ "Code quality", "contributing.html#code-quality", null ],
        [ "Testing", "contributing.html#testing", null ]
      ] ],
      [ "Development Tips", "contributing.html#development-tips", null ],
      [ "For maintainers", "contributing.html#for-maintainers", [
        [ "Versioning during PR merge", "contributing.html#versioning-during-pr-merge", null ]
      ] ]
    ] ],
    [ "Guidelines for Profiling, Performance, and Integration Testing of the Mata library", "benchmarking.html", [
      [ "Repositories", "benchmarking.html#repositories", null ],
      [ "Benchmarking in VeriFIT/mata", "benchmarking.html#benchmarking-in-verifitmata", [
        [ "Benchmarking through VeriFIT/mata <span class=\"tt\">./tests-integration/</span>", "benchmarking.html#benchmarking-through-verifitmata-tests-integration", [
          [ "Structure of the benchmarking infrastructure", "benchmarking.html#structure-of-the-benchmarking-infrastructure", null ],
          [ "Creating new benchmarking tests", "benchmarking.html#creating-new-benchmarking-tests", null ],
          [ "Run on one benchmark instance", "benchmarking.html#run-on-one-benchmark-instance", null ],
          [ "Run multiple benchmarks through the benchmarking tool <span class=\"tt\">pycobench</span>", "benchmarking.html#run-multiple-benchmarks-through-the-benchmarking-tool-pycobench", null ],
          [ "Additional benchmarking options", "benchmarking.html#additional-benchmarking-options", null ]
        ] ],
        [ "Optional optimization settings", "benchmarking.html#optional-optimization-settings", [
          [ "Profile-guided optimization", "benchmarking.html#profile-guided-optimization", null ]
        ] ],
        [ "Instrumenting the benchmarks for gcov", "benchmarking.html#instrumenting-the-benchmarks-for-gcov", null ],
        [ "Profiling", "benchmarking.html#profiling", [
          [ "Heap and stack space profiling", "benchmarking.html#heap-and-stack-space-profiling", null ],
          [ "Callgraph", "benchmarking.html#callgraph", null ]
        ] ]
      ] ]
    ] ],
    [ "The Mata file format for automata (.mata format)", "automata-format.html", [
      [ "Top-level file structure", "automata-format.html#top-level-file-structure", null ],
      [ "Alphabet type", "automata-format.html#alphabet-type", null ],
      [ "Automata by their transition type", "automata-format.html#automata-by-their-transition-type", [
        [ "NFA (Nondeterministic finite automata)", "automata-format.html#nfa-nondeterministic-finite-automata", null ],
        [ "AFA (Alternating finite automata)", "automata-format.html#afa-alternating-finite-automata", null ]
      ] ],
      [ "Distinguishing between states, symbols, and nodes", "automata-format.html#distinguishing-between-states-symbols-and-nodes", null ],
      [ "AFA and NFA Examples", "automata-format.html#afa-and-nfa-examples", null ],
      [ "Transducer", "automata-format.html#transducer", null ],
      [ "Special formulas and relations over symbols and transducer track names.", "automata-format.html#special-formulas-and-relations-over-symbols-and-transducer-track-names", null ],
      [ "Aliases", "automata-format.html#aliases", null ],
      [ "Attributes", "automata-format.html#attributes", null ],
      [ "How the Mata library reads the format", "automata-format.html#how-the-mata-library-reads-the-format", null ]
    ] ],
    [ "The `mata` command", "cli.html", [
      [ "Command tree", "cli.html#command-tree", null ],
      [ "Scripts", "cli.html#scripts", [
        [ "<span class=\"tt\">mata script run</span>", "cli.html#mata-script-run", null ],
        [ "<span class=\"tt\">mata script check</span>", "cli.html#mata-script-check", null ],
        [ "<span class=\"tt\">mata script repl</span>", "cli.html#mata-script-repl", null ]
      ] ],
      [ "Direct operations", "cli.html#direct-operations", [
        [ "Direct queries and exit status", "cli.html#direct-queries-and-exit-status", null ]
      ] ],
      [ "Conversion", "cli.html#conversion", [
        [ "Regex conventions", "cli.html#regex-conventions", null ],
        [ "DOT conventions", "cli.html#dot-conventions", null ]
      ] ],
      [ "Output conventions", "cli.html#output-conventions", null ],
      [ "Exit status", "cli.html#exit-status", null ],
      [ "Versions", "cli.html#versions", null ],
      [ "Why Rust", "cli.html#why-rust", null ],
      [ "Implementation notes", "cli.html#implementation-notes", null ]
    ] ],
    [ "(Auto)Mata Script Language", "script-language.html", [
      [ "A first example", "script-language.html#a-first-example", null ],
      [ "Design principles", "script-language.html#design-principles", null ],
      [ "Lexical structure", "script-language.html#lexical-structure", null ],
      [ "Grammar", "script-language.html#grammar", null ],
      [ "Values and sorts", "script-language.html#values-and-sorts", [
        [ "Checking", "script-language.html#checking", null ]
      ] ],
      [ "Definitions, functions and conditionals", "script-language.html#definitions-functions-and-conditionals", [
        [ "Functions", "script-language.html#functions", null ],
        [ "Pipelines", "script-language.html#pipelines", null ],
        [ "Lists", "script-language.html#lists", null ],
        [ "Loops and recursion", "script-language.html#loops-and-recursion", null ],
        [ "Termination", "script-language.html#termination", null ]
      ] ],
      [ "Inputs", "script-language.html#inputs", [
        [ "What loading does", "script-language.html#what-loading-does", null ]
      ] ],
      [ "Alphabets", "script-language.html#alphabets", null ],
      [ "Operations", "script-language.html#operations", [
        [ "Names", "script-language.html#names", null ],
        [ "Arguments", "script-language.html#arguments", null ],
        [ "One call per application", "script-language.html#one-call-per-application", null ],
        [ "NFA operations", "script-language.html#nfa-operations", null ],
        [ "NFT operations", "script-language.html#nft-operations", null ],
        [ "The <span class=\"tt\">automaton:</span> namespace", "script-language.html#the-automaton-namespace", null ],
        [ "The <span class=\"tt\">lazy:</span> namespace", "script-language.html#the-lazy-namespace", [
          [ "Plans and policies", "script-language.html#plans-and-policies", null ]
        ] ],
        [ "The <span class=\"tt\">ws1s:</span> namespace", "script-language.html#the-ws1s-namespace", null ],
        [ "Other namespaces", "script-language.html#other-namespaces", null ],
        [ "Core functions", "script-language.html#core-functions", null ]
      ] ],
      [ "Reporting results", "script-language.html#reporting-results", [
        [ "Exit status", "script-language.html#script-exit-status", null ],
        [ "Witnesses", "script-language.html#witnesses", null ]
      ] ],
      [ "Timing", "script-language.html#timing", null ],
      [ "Options", "script-language.html#options", null ],
      [ "Optimizer", "script-language.html#optimizer", null ],
      [ "Portable core", "script-language.html#portable-core", null ],
      [ "Script information", "script-language.html#script-information", null ],
      [ "Versions", "script-language.html#script-versions", null ],
      [ "Examples", "script-language.html#examples", null ],
      [ "Open questions", "script-language.html#open-questions", null ]
    ] ],
    [ "Branches", "branches.html", [
      [ "Main branches", "branches.html#main-branches", [
        [ "<a href=\"https://github.com/VeriFIT/mata/tree/master\"><span class=\"tt\">master</span></a>", "branches.html#masterhttpsgithubcomverifitmatatreemaster", null ],
        [ "<a href=\"https://github.com/VeriFIT/mata/tree/devel\"><span class=\"tt\">devel</span></a>", "branches.html#develhttpsgithubcomverifitmatatreedevel", null ]
      ] ],
      [ "Backups", "branches.html#backups", [
        [ "<a href=\"https://github.com/VeriFIT/mata/tree/simulation-samo538.bak\"><span class=\"tt\">simulation-samo538.bak</span></a>", "branches.html#simulation-samo538bakhttpsgithubcomverifitmatatreesimulation-samo538bak", null ],
        [ "<a href=\"https://github.com/VeriFIT/mata/tree/simulation-reduction-rules-samo538.bak\"><span class=\"tt\">simulation-reduction-rules-samo538.bak</span></a>", "branches.html#simulation-reduction-rules-samo538bakhttpsgithubcomverifitmatatreesimulation-reduction-rules-samo538bak", null ],
        [ "<a href=\"https://github.com/VeriFIT/mata/tree/boost-determinization-inclusion-lacko.bak\"><span class=\"tt\">boost-determinization-inclusion-lacko.bak</span></a>", "branches.html#boost-determinization-inclusion-lackobakhttpsgithubcomverifitmatatreeboost-determinization-inclusion-lackobak", null ]
      ] ]
    ] ],
    [ "Todo List", "todo.html", null ],
    [ "Deprecated List", "deprecated.html", null ],
    [ "Namespaces", "namespaces.html", [
      [ "Namespace List", "namespaces.html", "namespaces_dup" ],
      [ "Namespace Members", "namespacemembers.html", [
        [ "All", "namespacemembers.html", "namespacemembers_dup" ],
        [ "Functions", "namespacemembers_func.html", "namespacemembers_func" ],
        [ "Variables", "namespacemembers_vars.html", null ],
        [ "Typedefs", "namespacemembers_type.html", null ],
        [ "Enumerations", "namespacemembers_enum.html", null ]
      ] ]
    ] ],
    [ "Concepts", "concepts.html", "concepts" ],
    [ "Classes", "annotated.html", [
      [ "Class List", "annotated.html", "annotated_dup" ],
      [ "Class Hierarchy", "hierarchy.html", "hierarchy" ],
      [ "Class Members", "functions.html", [
        [ "All", "functions.html", "functions_dup" ],
        [ "Functions", "functions_func.html", "functions_func" ],
        [ "Variables", "functions_vars.html", "functions_vars" ],
        [ "Typedefs", "functions_type.html", null ],
        [ "Enumerations", "functions_enum.html", null ],
        [ "Related Symbols", "functions_rela.html", null ]
      ] ]
    ] ],
    [ "Files", "files.html", [
      [ "File List", "files.html", "files_dup" ],
      [ "File Members", "globals.html", [
        [ "All", "globals.html", null ],
        [ "Enumerations", "globals_enum.html", null ],
        [ "Macros", "globals_defs.html", null ]
      ] ]
    ] ]
  ] ]
];

var NAVTREEINDEX =
[
"abstraction_8hh.html",
"classmata_1_1AutomatonBase.html#ad58c5681cd3badbc60d1dbd710758853",
"classmata_1_1Delta.html#af95eabc5cce7c00fdf3b1d017b549d67",
"classmata_1_1FormulaNode.html#abee7a24cca479863dd4d24eeee5aa664afb278fa5defd7e699fcbc930c3e76ccd",
"classmata_1_1NameStore.html#a982f9ca59efe7dc399c5b49c5529c12f",
"classmata_1_1StatePost.html#a78d078fbe97816c2b52a390880ea75ab",
"classmata_1_1applications_1_1strings_1_1replace_1_1ReluctantReplace.html#a08c61764a33d16af7bd4a0b3233fc688",
"classmata_1_1nfa_1_1Nfa.html#aa6ea20e9444cd2ef2b09c3245ee65e4c",
"classmata_1_1nft_1_1Nft.html#a1eb56e3967c0132d2b5be257f26a93d1",
"classmata_1_1nft_1_1Nft.html#affb3e6ae15c0ecf5112d5217f5a9fed9",
"classmata_1_1posts_1_1DeltaBase.html#abbd32a959fc44736c918af7c2e407f91",
"classmata_1_1posts_1_1Post.html#a29790c28710ec0e64b48c2f4edd0b08c",
"classmata_1_1posts_1_1PostMoves.html#a64c9093212f4e6561451e00b28c080c0",
"classmata_1_1ta_1_1RankedAlphabet.html#a752eca290eb2354d56ba4327569393c4",
"classmata_1_1utils_1_1OrdVector.html#aa12fda36a157f8be0060a456b38051c1",
"classmata_1_1utils_1_1SparseSet.html#a85705d7a825cbe91070d0b680a4af642",
"contributing.html#code-quality",
"namespacemata_1_1applications_1_1strings_1_1seg__nfa.html#aa47d2a4ae0b3c240e9aea6dd8de61c82",
"namespacemata_1_1nft.html#afdf43c73ef1a41781f6454aaa6e1878ea0db377921f4ce762c62526131097968f",
"nfa_8hh.html",
"structmata_1_1PostWorkspace.html#a25c46a9aaf912de7875cb16c2c23d8d8",
"structmata_1_1parser_1_1ParsedSection.html",
"structmata_1_1utils_1_1DeltaAllocator.html#ab4afa97a69c40dfdd3654cfe2b5a27a8"
];

var SYNCONMSG = 'click to disable panel synchronization';
var SYNCOFFMSG = 'click to enable panel synchronization';
var LISTOFALLMEMBERS = 'List of all members';