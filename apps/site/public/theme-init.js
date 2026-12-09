(function () {
	var root = document.documentElement;
	var stored = null;
	try {
		stored = localStorage.getItem('rcord-site-theme');
	} catch (error) {
		stored = null;
	}
	var theme = stored === 'light' || stored === 'dark' ? stored : matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
	root.setAttribute('data-theme', theme);
	root.classList.add('js');
})();
