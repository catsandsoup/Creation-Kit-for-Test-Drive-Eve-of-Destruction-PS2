/* Search box for the Community Editor documentation.

   The pages open as local files, so they cannot read each other. This script searches
   search_index.js, which code/script/generate_doc_search_index.py builds from the pages.
   It adds the search box to the header bar, lists matching sections while you type, and
   highlights the words on the page that a result opens (page.html?q=words#section). */

(function ()
{
	"use strict";

	var MAX_RESULTS = 25;
	var SNIPPET = 170;

	function words(query)
	{
		return query.toLowerCase().split(/\s+/).filter(function (w) { return w.length > 0; });
	}

	function escapeHtml(s)
	{
		return s.replace(/[&<>"]/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;" }[c]; });
	}

	function escapeRegExp(s)
	{
		return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
	}

	function markWords(text, list)
	{
		if (list.length === 0) { return escapeHtml(text); }
		// Match on the raw text and escape each piece: matching on escaped text would split "&amp;" for a search "amp".
		var re = new RegExp("(" + list.map(escapeRegExp).join("|") + ")", "gi");
		return text.split(re).map(function (part, i) { return i % 2 === 1 ? "<mark>" + escapeHtml(part) + "</mark>" : escapeHtml(part); }).join("");
	}

	function countOf(hay, w)
	{
		var n = 0, at = hay.indexOf(w);
		while (at !== -1 && n < 20) { n++; at = hay.indexOf(w, at + w.length); }
		return n;
	}

	// Flat list of sections, with lower-case copies for matching.
	function buildEntries()
	{
		var entries = [];
		(window.DOC_SEARCH_INDEX || []).forEach(function (page)
		{
			page.sections.forEach(function (s)
			{
				entries.push({
					file: page.file, page: page.title, anchor: s[0], title: s[1], text: s[2],
					lowPage: page.title.toLowerCase(), lowTitle: s[1].toLowerCase(), lowText: s[2].toLowerCase()
				});
			});
		});
		return entries;
	}

	function search(entries, query)
	{
		var list = words(query);
		if (list.length === 0) { return []; }
		var phrase = list.join(" ");
		var wordStart = list.map(function (w) { return new RegExp("\\b" + escapeRegExp(w)); });
		var hits = [];
		entries.forEach(function (e)
		{
			var score = 0;
			for (var i = 0; i < list.length; i++)
			{
				var w = list[i];
				var inTitle = e.lowTitle.indexOf(w) !== -1;
				var inPage = e.lowPage.indexOf(w) !== -1;
				var inText = countOf(e.lowText, w);
				if (!inTitle && !inPage && inText === 0) { return; }
				score += (inTitle ? 30 : 0) + (inPage ? 8 : 0) + Math.min(inText, 10);
				if (wordStart[i].test(e.lowTitle)) { score += 10; }
			}
			if (list.length > 1 && (e.lowTitle.indexOf(phrase) !== -1 || e.lowText.indexOf(phrase) !== -1)) { score += 40; }
			hits.push({ entry: e, score: score });
		});
		hits.sort(function (a, b) { return b.score - a.score; });
		return hits.slice(0, MAX_RESULTS).map(function (h) { return h.entry; });
	}

	function snippet(e, list)
	{
		var text = e.text;
		var first = -1;
		list.forEach(function (w)
		{
			var at = e.lowText.indexOf(w);
			if (at !== -1 && (first === -1 || at < first)) { first = at; }
		});
		if (first === -1) { first = 0; }
		var start = Math.max(0, first - 50);
		if (start > 0) { var space = text.indexOf(" ", start); if (space !== -1 && space < first) { start = space + 1; } }
		var cut = text.substr(start, SNIPPET);
		return (start > 0 ? "&hellip; " : "") + markWords(cut, list) + (start + SNIPPET < text.length ? " &hellip;" : "");
	}

	function targetUrl(e, query)
	{
		return e.file + "?q=" + encodeURIComponent(query) + (e.anchor ? "#" + e.anchor : "");
	}

	function buildBox()
	{
		var bar = document.querySelector(".site-header .bar");
		if (!bar) { return; }

		var box = document.createElement("div");
		box.className = "doc-search";
		box.innerHTML =
			"<input type=\"search\" placeholder=\"Search\" autocomplete=\"off\" spellcheck=\"false\"" +
			" aria-label=\"Search the documentation\" title=\"Search the documentation (press /)\">" +
			"<ul class=\"doc-search-results\" role=\"listbox\" hidden></ul>";
		bar.appendChild(box);

		var input = box.querySelector("input");
		var list = box.querySelector("ul");
		var entries = null;
		var current = -1;

		function items() { return list.querySelectorAll("li[role=option]"); }

		function select(i)
		{
			var all = items();
			if (all.length === 0) { current = -1; return; }
			current = (i + all.length) % all.length;
			for (var k = 0; k < all.length; k++) { all[k].setAttribute("aria-selected", k === current ? "true" : "false"); }
			all[current].scrollIntoView({ block: "nearest" });
		}

		// Empty the list too, so Enter and the arrow keys cannot reach the results of an old query.
		function close() { list.hidden = true; list.innerHTML = ""; current = -1; }

		function render()
		{
			var query = input.value.trim();
			if (query === "") { close(); clearPage(); return; }
			if (entries === null) { entries = buildEntries(); }
			if (entries.length === 0)
			{
				list.innerHTML = "<li class=\"doc-search-empty\">The search index is missing.</li>";
				list.hidden = false;
				return;
			}
			var found = search(entries, query);
			var wl = words(query);
			if (found.length === 0)
			{
				list.innerHTML = "<li class=\"doc-search-empty\">No results for &ldquo;" + escapeHtml(query) + "&rdquo;.</li>";
			}
			else
			{
				list.innerHTML = found.map(function (e)
				{
					var where = e.title === e.page ? escapeHtml(e.page) : escapeHtml(e.page) + " &rsaquo; " + markWords(e.title, wl);
					return "<li role=\"option\" aria-selected=\"false\"><a href=\"" + escapeHtml(targetUrl(e, query)) + "\">" +
						"<span class=\"doc-search-where\">" + where + "</span>" +
						"<span class=\"doc-search-snippet\">" + snippet(e, wl) + "</span></a></li>";
				}).join("");
			}
			list.hidden = false;
			current = -1;
		}

		input.addEventListener("input", render);
		input.addEventListener("focus", function () { if (input.value.trim() !== "") { render(); } });
		input.addEventListener("keydown", function (ev)
		{
			if (ev.key === "ArrowDown" || ev.key === "ArrowUp")
			{
				ev.preventDefault();
				if (list.hidden) { render(); }
				if (!list.hidden) { select(ev.key === "ArrowDown" ? current + 1 : current - 1); }
			}
			else if (ev.key === "Enter")
			{
				var all = items();
				if (!list.hidden && all.length > 0) { ev.preventDefault(); all[current < 0 ? 0 : current].querySelector("a").click(); }
			}
			else if (ev.key === "Escape")
			{
				if (!list.hidden) { close(); } else { input.value = ""; clearPage(); input.blur(); }
			}
		});
		document.addEventListener("mousedown", function (ev) { if (!box.contains(ev.target)) { close(); } });
		document.addEventListener("keydown", function (ev)
		{
			var t = ev.target;
			var typing = t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable);
			if (ev.key === "/" && !typing && !ev.ctrlKey && !ev.altKey && !ev.metaKey)
			{
				ev.preventDefault();
				input.focus();
				input.select();
			}
		});
		// A result link to the page that is already open only changes the hash: highlight again.
		list.addEventListener("click", function (ev)
		{
			var a = ev.target.closest("a");
			if (!a) { return; }
			var url = new URL(a.href, location.href);
			if (url.pathname === location.pathname)
			{
				ev.preventDefault();
				history.replaceState(null, "", url.search + url.hash);
				close();
				showTarget(highlightPage(words(url.searchParams.get("q") || ""), url.hash.slice(1)));
			}
		});
		return input;
	}

	// Highlight the search words on this page. Returns the element to show: the first hit in the
	// target section, else the section heading (its text may match only in the index), else the first hit.
	function highlightPage(list, anchor)
	{
		var section = anchor ? document.getElementById(anchor) : null;
		var main = document.querySelector("main");
		if (!main) { return section; }
		Array.prototype.forEach.call(main.querySelectorAll("mark.doc-search-hit"), function (m)
		{
			m.replaceWith(document.createTextNode(m.textContent));
		});
		main.normalize();
		if (list.length === 0) { return section; }

		// The whole phrase when the page has it, else each word: "start road" must not mark every "start".
		// A phrase split by a tag (start <b>road</b>) is not found in one text node: then use the words.
		var re = null;
		var nodes = [];
		function collect(parts)
		{
			re = new RegExp("(" + parts.join("|") + ")", "gi");
			nodes = [];
			var walker = document.createTreeWalker(main, NodeFilter.SHOW_TEXT, {
				acceptNode: function (n)
				{
					var p = n.parentNode;
					if (!p || /^(SCRIPT|STYLE)$/.test(p.nodeName)) { return NodeFilter.FILTER_REJECT; }
					re.lastIndex = 0;
					return re.test(n.nodeValue) ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP;
				}
			});
			while (walker.nextNode()) { nodes.push(walker.currentNode); }
		}
		if (list.length > 1) { collect([list.map(escapeRegExp).join("\\s+")]); }
		if (nodes.length === 0) { collect(list.map(escapeRegExp)); }
		nodes.forEach(function (n)
		{
			var frag = document.createDocumentFragment();
			var text = n.nodeValue, last = 0, m;
			re.lastIndex = 0;
			while ((m = re.exec(text)) !== null)
			{
				if (m.index > last) { frag.appendChild(document.createTextNode(text.slice(last, m.index))); }
				var mark = document.createElement("mark");
				mark.className = "doc-search-hit";
				mark.textContent = m[0];
				frag.appendChild(mark);
				last = m.index + m[0].length;
			}
			if (last < text.length) { frag.appendChild(document.createTextNode(text.slice(last))); }
			n.parentNode.replaceChild(frag, n);
		});

		var hits = main.querySelectorAll("mark.doc-search-hit");
		if (!section) { return hits.length > 0 ? hits[0] : null; }
		for (var i = 0; i < hits.length; i++)
		{
			if (section.compareDocumentPosition(hits[i]) & Node.DOCUMENT_POSITION_FOLLOWING) { return hits[i]; }
		}
		return section;
	}

	// An empty search box shows no highlights. The q= goes from the address too, so a reload does not mark the words again.
	function clearPage()
	{
		highlightPage([], "");
		var url = new URL(location.href);
		if (url.searchParams.has("q"))
		{
			url.searchParams.delete("q");
			history.replaceState(null, "", url.href);
		}
	}

	function showTarget(target)
	{
		if (target) { target.scrollIntoView({ block: "center", behavior: "instant" }); }
	}

	function start()
	{
		var input = buildBox();
		var query = new URLSearchParams(location.search).get("q") || "";
		if (query !== "")
		{
			if (input) { input.value = query; }
			var target = highlightPage(words(query), location.hash.slice(1));
			// The browser scrolls to the #section after the page loads: scroll to the hit after that.
			var later = function () { requestAnimationFrame(function () { showTarget(target); }); };
			if (document.readyState === "complete") { later(); } else { window.addEventListener("load", later); }
		}
	}

	if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", start); } else { start(); }
})();
