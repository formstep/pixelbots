// Sets a mockup's size, appearance and text size from its address, so one file shows every
// variant: bots.html?w=375&theme=light&size=ax3. Without it a page is 393 wide, dark, "large".
// A page whose <html> has data-keep-theme (the -light pages) keeps its own appearance.
(function () {
  var q = new URLSearchParams(location.search), root = document.documentElement;
  var device = { "440": "plus", "402": "max", "393": "pro", "375": "se" }[q.get("w")];
  if (device) root.dataset.device = device;
  if (q.get("theme") && !root.hasAttribute("data-keep-theme")) root.dataset.theme = q.get("theme");
  if (q.get("size")) root.dataset.size = q.get("size");
})();
