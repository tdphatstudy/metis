"""Shared deterministic five-page workload; importing does not start a server."""
DOC=''.join(f'<p>Paragraph {i}: deterministic documentation for the Metis browser resource acceptance fixture.</p>'for i in range(250))
TABLE='<table>'+''.join(f'<tr><td>row {i}</td><td>value {i*i}</td><td>reference {i+1}</td></tr>'for i in range(80))+'</table>'
CODE='<pre>'+''.join(f'    let value_{i} = calculate({i}); // preserved indentation and code content\n'for i in range(400))+'</pre>'
FORM='<form method=post>'+''.join(f'<input name=field{i} value=value{i}>'for i in range(50))+'<button>Submit</button></form>'
JS=''.join(f'<p id=p{i}>before {i}</p>'for i in range(200))+"<script>for(let i=0;i<100;i++)document.getElementById('p'+i).textContent='changed '+i;</script>"
PAGES=[DOC,TABLE,CODE,FORM,JS]
