// Load Mermaid from CDN and initialize
(function() {
    const script = document.createElement('script');
    script.src = 'https://cdn.jsdelivr.net/npm/mermaid@10/dist/mermaid.min.js';
    script.async = true;

    script.onload = function() {
        mermaid.initialize({
            startOnLoad: false,
            theme: 'default',
            securityLevel: 'loose',
            flowchart: {
                useMaxWidth: true,
                htmlLabels: true
            }
        });

        // Find all mermaid code blocks and render them
        document.querySelectorAll('pre code.language-mermaid').forEach(function(el) {
            const pre = el.parentElement;
            const container = document.createElement('div');
            container.className = 'mermaid';
            container.textContent = el.textContent;
            pre.parentNode.replaceChild(container, pre);
        });

        mermaid.run();
    };

    document.head.appendChild(script);
})();